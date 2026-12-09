//! Port of `Drupal\Component\Diff`: `Diff` (sebastian/diff 7 `Differ` +
//! `DiffOpOutputBuilder`), `DiffFormatter`, `MappedDiff`, `WordLevelDiff`
//! and `HWLDFWordAccumulator`.
//!
//! The longest common subsequence is computed exactly like sebastian/diff
//! (same tie-breaking), so the edit sequences are the same as PHP's: config
//! synchronisation shows the same diff.

/// The kind of a [`DiffOp`] (`$op->type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffOpType {
    Copy,
    Add,
    Delete,
    Change,
}

impl DiffOpType {
    /// The PHP `type` string.
    pub fn as_str(self) -> &'static str {
        match self {
            DiffOpType::Copy => "copy",
            DiffOpType::Add => "add",
            DiffOpType::Delete => "delete",
            DiffOpType::Change => "change",
        }
    }
}

/// `DiffOp`: `orig` and `closing` are `None` where PHP has `FALSE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffOp {
    pub kind: DiffOpType,
    pub orig: Option<Vec<String>>,
    pub closing: Option<Vec<String>>,
}

impl DiffOp {
    fn copy(lines: Vec<String>) -> Self {
        DiffOp {
            kind: DiffOpType::Copy,
            orig: Some(lines.clone()),
            closing: Some(lines),
        }
    }

    fn norig(&self) -> usize {
        self.orig.as_ref().map_or(0, Vec::len)
    }

    fn nclosing(&self) -> usize {
        self.closing.as_ref().map_or(0, Vec::len)
    }
}

/// sebastian/diff line types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Old,
    Added,
    Removed,
}

/// `new Diff($from_lines, $to_lines)`: the edits that turn `from` into `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    edits: Vec<DiffOp>,
}

impl Diff {
    pub fn new<S: AsRef<str>>(from: &[S], to: &[S]) -> Self {
        let from: Vec<&str> = from.iter().map(AsRef::as_ref).collect();
        let to: Vec<&str> = to.iter().map(AsRef::as_ref).collect();
        Diff {
            edits: to_ops(&diff_to_array(&from, &to)),
        }
    }

    /// `getEdits()`.
    pub fn edits(&self) -> &[DiffOp] {
        &self.edits
    }
}

/// `Differ::diffToArray()` for two line arrays.
fn diff_to_array<'a>(from: &[&'a str], to: &[&'a str]) -> Vec<(&'a str, Line)> {
    // getArrayDiffParted(): common prefix and suffix.
    let prefix = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    let (from_rest, to_rest) = (&from[prefix..], &to[prefix..]);
    let suffix = from_rest
        .iter()
        .rev()
        .zip(to_rest.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let from_mid = &from_rest[..from_rest.len() - suffix];
    let to_mid = &to_rest[..to_rest.len() - suffix];

    // selectLcsImplementation(): 144 bytes per matrix cell, 100 MiB limit.
    let min = from_mid.len().min(to_mid.len()) as u128;
    let common = if 144 * min * min > 100 * 1024 * 1024 {
        lcs_memory_efficient(from_mid, to_mid)
    } else {
        lcs_time_efficient(from_mid, to_mid)
    };

    let mut diff: Vec<(&str, Line)> = Vec::with_capacity(from.len() + to.len());
    diff.extend(from[..prefix].iter().map(|t| (*t, Line::Old)));
    let (mut fi, mut ti) = (0, 0);
    for token in common {
        while fi < from_mid.len() && from_mid[fi] != token {
            diff.push((from_mid[fi], Line::Removed));
            fi += 1;
        }
        while ti < to_mid.len() && to_mid[ti] != token {
            diff.push((to_mid[ti], Line::Added));
            ti += 1;
        }
        diff.push((token, Line::Old));
        fi += 1;
        ti += 1;
    }
    diff.extend(from_mid.iter().skip(fi).map(|t| (*t, Line::Removed)));
    diff.extend(to_mid.iter().skip(ti).map(|t| (*t, Line::Added)));
    diff.extend(
        from_rest[from_rest.len() - suffix..]
            .iter()
            .map(|t| (*t, Line::Old)),
    );
    // The line-ending warning pseudo-line is skipped by toOpsArray().
    diff
}

/// `TimeEfficientLongestCommonSubsequenceCalculator::calculate()`.
fn lcs_time_efficient<'a>(from: &[&'a str], to: &[&'a str]) -> Vec<&'a str> {
    let (n, m) = (from.len(), to.len());
    let width = n + 1;
    let mut matrix = vec![0u32; width * (m + 1)];
    for j in 1..=m {
        for i in 1..=n {
            let o = j * width + i;
            let first_or_last = if from[i - 1] == to[j - 1] {
                matrix[o - width - 1] + 1
            } else {
                0
            };
            matrix[o] = if matrix[o - 1] > matrix[o - width] {
                first_or_last.max(matrix[o - 1])
            } else {
                first_or_last.max(matrix[o - width])
            };
        }
    }
    let mut common = Vec::new();
    let (mut i, mut j) = (n, m);
    while i > 0 && j > 0 {
        if from[i - 1] == to[j - 1] {
            common.push(from[i - 1]);
            i -= 1;
            j -= 1;
        } else {
            let o = j * width + i;
            if matrix[o - width] > matrix[o - 1] {
                j -= 1;
            } else {
                i -= 1;
            }
        }
    }
    common.reverse();
    common
}

/// `MemoryEfficientLongestCommonSubsequenceCalculator::calculate()`
/// (Hirschberg).
fn lcs_memory_efficient<'a>(from: &[&'a str], to: &[&'a str]) -> Vec<&'a str> {
    match from.len() {
        0 => return Vec::new(),
        1 => {
            return if to.contains(&from[0]) {
                vec![from[0]]
            } else {
                Vec::new()
            };
        }
        _ => {}
    }
    let i = from.len() / 2;
    let (from_start, from_end) = from.split_at(i);
    let ll_b = lcs_length(from_start.iter(), to.iter(), to.len());
    let ll_e = lcs_length(from_end.iter().rev(), to.iter().rev(), to.len());
    let (mut j_max, mut max) = (0, 0);
    for j in 0..=to.len() {
        let mm = ll_b[j] + ll_e[to.len() - j];
        if mm >= max {
            max = mm;
            j_max = j;
        }
    }
    let (to_start, to_end) = to.split_at(j_max);
    let mut out = lcs_memory_efficient(from_start, to_start);
    out.extend(lcs_memory_efficient(from_end, to_end));
    out
}

fn lcs_length<'s, 'a: 's, F, T>(from: F, to: T, to_len: usize) -> Vec<u32>
where
    F: Iterator<Item = &'s &'a str>,
    T: Iterator<Item = &'s &'a str> + Clone,
{
    let mut current = vec![0u32; to_len + 1];
    for a in from {
        let prev = current.clone();
        for (j, b) in to.clone().enumerate() {
            current[j + 1] = if a == b {
                prev[j] + 1
            } else {
                current[j].max(prev[j + 1])
            };
        }
    }
    current
}

/// `DiffOpOutputBuilder::toOpsArray()`: removals followed by additions are
/// one change; runs of the same type are one op.
fn to_ops(diff: &[(&str, Line)]) -> Vec<DiffOp> {
    let lines = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let hunk = |mode: Line, source: &[&str]| match mode {
        Line::Old => DiffOp::copy(lines(source)),
        Line::Added => DiffOp {
            kind: DiffOpType::Add,
            orig: None,
            closing: Some(lines(source)),
        },
        Line::Removed => DiffOp {
            kind: DiffOpType::Delete,
            orig: Some(lines(source)),
            closing: None,
        },
    };
    let mut ops = Vec::new();
    let mut mode: Option<Line> = None;
    let mut source: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < diff.len() {
        let (token, kind) = diff[i];
        if kind == Line::Removed {
            if let Some(m) = mode.take() {
                ops.push(hunk(m, &source));
            }
            let removed: Vec<&str> = diff[i..]
                .iter()
                .take_while(|(_, k)| *k == Line::Removed)
                .map(|(t, _)| *t)
                .collect();
            let mut n = i + removed.len();
            let added: Vec<&str> = diff[n..]
                .iter()
                .take_while(|(_, k)| *k == Line::Added)
                .map(|(t, _)| *t)
                .collect();
            n += added.len();
            if added.is_empty() {
                ops.push(hunk(Line::Removed, &removed));
            } else {
                ops.push(DiffOp {
                    kind: DiffOpType::Change,
                    orig: Some(lines(&removed)),
                    closing: Some(lines(&added)),
                });
            }
            source.clear();
            i = n;
            continue;
        }
        match mode {
            None => mode = Some(kind),
            Some(m) if m != kind => {
                ops.push(hunk(m, &source));
                mode = Some(kind);
                source.clear();
            }
            _ => {}
        }
        source.push(token);
        i += 1;
    }
    if let Some(m) = mode {
        ops.push(hunk(m, &source));
    }
    ops
}

/// One block of a formatted diff (`_block($xbeg, $xlen, $ybeg, $ylen,
/// $edits)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffBlock {
    pub xbeg: usize,
    pub xlen: usize,
    pub ybeg: usize,
    pub ylen: usize,
    pub edits: Vec<DiffOp>,
}

/// `DiffFormatter`: a plain text diff (`2c2`, `< old`, `---`, `> new`).
#[derive(Debug, Clone)]
pub struct DiffFormatter {
    pub show_header: bool,
    pub leading_context_lines: usize,
    pub trailing_context_lines: usize,
}

impl Default for DiffFormatter {
    fn default() -> Self {
        DiffFormatter {
            show_header: true,
            leading_context_lines: 0,
            trailing_context_lines: 0,
        }
    }
}

impl DiffFormatter {
    /// `format($diff)`.
    pub fn format(&self, diff: &Diff) -> String {
        let mut out = String::new();
        for b in self.blocks(diff) {
            self.block(&mut out, b.xbeg, b.xlen, b.ybeg, b.ylen, &b.edits);
        }
        out
    }

    /// The blocks that `format()` passes to `_block()`: the changed edits
    /// with their leading and trailing context lines (the table formatter
    /// of `Drupal\Core\Diff\DiffFormatter` formats the same blocks).
    pub fn blocks(&self, diff: &Diff) -> Vec<DiffBlock> {
        let (nlead, ntrail) = (self.leading_context_lines, self.trailing_context_lines);
        let mut out = Vec::new();
        let (mut x0, mut y0) = (0usize, 0usize);
        let (mut xi, mut yi) = (1usize, 1usize);
        let mut block: Option<Vec<DiffOp>> = None;
        let mut context: Vec<String> = Vec::new();
        for edit in diff.edits() {
            if edit.kind == DiffOpType::Copy {
                let orig = edit.orig.clone().unwrap_or_default();
                if block.is_some() {
                    if orig.len() <= nlead + ntrail {
                        if let Some(b) = &mut block {
                            b.push(edit.clone());
                        }
                    } else {
                        let mut b = block.take().unwrap_or_default();
                        if ntrail > 0 {
                            b.push(DiffOp::copy(orig.iter().take(ntrail).cloned().collect()));
                        }
                        out.push(DiffBlock {
                            xbeg: x0,
                            xlen: ntrail + xi - x0,
                            ybeg: y0,
                            ylen: ntrail + yi - y0,
                            edits: b,
                        });
                    }
                }
                context = orig;
            } else {
                if block.is_none() {
                    // array_slice($context, count($context) - $nlead): a
                    // negative offset counts from the end.
                    let count = context.len() as i64;
                    let offset = count - nlead as i64;
                    let start = if offset >= 0 {
                        offset
                    } else {
                        (count + offset).max(0)
                    } as usize;
                    context = context.split_off(start.min(context.len()));
                    x0 = xi - context.len();
                    y0 = yi - context.len();
                    let mut b = Vec::new();
                    if !context.is_empty() {
                        b.push(DiffOp::copy(context.clone()));
                    }
                    block = Some(b);
                }
                if let Some(b) = &mut block {
                    b.push(edit.clone());
                }
            }
            xi += edit.norig();
            yi += edit.nclosing();
        }
        if let Some(b) = block {
            out.push(DiffBlock {
                xbeg: x0,
                xlen: xi - x0,
                ybeg: y0,
                ylen: yi - y0,
                edits: b,
            });
        }
        out
    }

    fn block(
        &self,
        out: &mut String,
        xbeg: usize,
        xlen: usize,
        ybeg: usize,
        ylen: usize,
        edits: &[DiffOp],
    ) {
        if self.show_header {
            let range = |beg: usize, len: usize| {
                if len > 1 {
                    format!("{beg},{}", beg + len - 1)
                } else {
                    beg.to_string()
                }
            };
            let op = if xlen > 0 {
                if ylen > 0 { 'c' } else { 'd' }
            } else {
                'a'
            };
            out.push_str(&format!("{}{op}{}\n", range(xbeg, xlen), range(ybeg, ylen)));
        }
        let lines = |out: &mut String, lines: &Option<Vec<String>>, prefix: char| {
            for l in lines.iter().flatten() {
                out.push(prefix);
                out.push(' ');
                out.push_str(l);
                out.push('\n');
            }
        };
        for edit in edits {
            match edit.kind {
                DiffOpType::Copy => lines(out, &edit.orig, ' '),
                DiffOpType::Add => lines(out, &edit.closing, '>'),
                DiffOpType::Delete => lines(out, &edit.orig, '<'),
                DiffOpType::Change => {
                    lines(out, &edit.orig, '<');
                    out.push_str("---\n");
                    lines(out, &edit.closing, '>');
                }
            }
        }
    }
}

/// `MappedDiff`: diffs the mapped lines, then puts the original lines in
/// the edits.
pub fn mapped_diff<S: AsRef<str>>(
    from: &[S],
    to: &[S],
    mapped_from: &[S],
    mapped_to: &[S],
) -> Diff {
    let mut diff = Diff::new(mapped_from, mapped_to);
    let (mut xi, mut yi) = (0usize, 0usize);
    let slice = |lines: &[S], start: usize, len: usize| -> Vec<String> {
        lines
            .iter()
            .skip(start)
            .take(len)
            .map(|s| s.as_ref().to_owned())
            .collect()
    };
    for edit in &mut diff.edits {
        if let Some(orig) = &mut edit.orig {
            *orig = slice(from, xi, orig.len());
            xi += orig.len();
        }
        if let Some(closing) = &mut edit.closing {
            *closing = slice(to, yi, closing.len());
            yi += closing.len();
        }
    }
    diff
}

/// `WordLevelDiff`: a diff of the words of some lines, for highlighting
/// changes inside lines.
#[derive(Debug, Clone)]
pub struct WordLevelDiff {
    diff: Diff,
}

/// `WordLevelDiff::MAX_LINE_LENGTH`.
pub const MAX_LINE_LENGTH: usize = 10000;

fn is_hspace(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | 0x0b | 0x0c | b'\r')
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// `WordLevelDiff::_split()`: words with their trailing space, and words.
fn split_words<S: AsRef<str>>(lines: &[S]) -> (Vec<String>, Vec<String>) {
    let mut words = Vec::new();
    let mut stripped = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let line = line.as_ref();
        if n > 0 {
            words.push("\n".to_owned());
            stripped.push("\n".to_owned());
        }
        if line.chars().count() > MAX_LINE_LENGTH {
            words.push(line.to_owned());
            stripped.push(line.to_owned());
            continue;
        }
        // / ( [^\S\n]+ | [0-9_A-Za-z\x80-\xff]+ | . ) (?: (?!< \n) [^\S\n])? /xs
        let b = line.as_bytes();
        let mut i = 0;
        while i < b.len() {
            let start = i;
            if is_hspace(b[i]) {
                i += b[i..].iter().take_while(|c| is_hspace(**c)).count();
            } else if is_word(b[i]) {
                i += b[i..].iter().take_while(|c| is_word(**c)).count();
            } else {
                i += 1;
            }
            let word_end = i;
            if i < b.len() && is_hspace(b[i]) {
                i += 1;
            }
            words.push(String::from_utf8_lossy(&b[start..i]).into_owned());
            stripped.push(String::from_utf8_lossy(&b[start..word_end]).into_owned());
        }
    }
    (words, stripped)
}

impl WordLevelDiff {
    pub fn new<S: AsRef<str>>(orig_lines: &[S], closing_lines: &[S]) -> Self {
        let (orig_words, orig_stripped) = split_words(orig_lines);
        let (closing_words, closing_stripped) = split_words(closing_lines);
        WordLevelDiff {
            diff: mapped_diff(
                &orig_words,
                &closing_words,
                &orig_stripped,
                &closing_stripped,
            ),
        }
    }

    /// `getEdits()`.
    pub fn edits(&self) -> &[DiffOp] {
        self.diff.edits()
    }

    /// `orig()`: the original lines with changed words marked.
    pub fn orig(&self) -> Vec<String> {
        let mut acc = WordAccumulator::default();
        for edit in self.edits() {
            match (&edit.kind, &edit.orig) {
                (DiffOpType::Copy, Some(o)) => acc.add_words(o, ""),
                (DiffOpType::Copy, None) => {}
                (_, Some(o)) if !o.is_empty() => acc.add_words(o, "mark"),
                _ => {}
            }
        }
        acc.lines()
    }

    /// `closing()`: the new lines with changed words marked.
    pub fn closing(&self) -> Vec<String> {
        let mut acc = WordAccumulator::default();
        for edit in self.edits() {
            match (&edit.kind, &edit.closing) {
                (DiffOpType::Copy, Some(c)) => acc.add_words(c, ""),
                (DiffOpType::Copy, None) => {}
                (_, Some(c)) if !c.is_empty() => acc.add_words(c, "mark"),
                _ => {}
            }
        }
        acc.lines()
    }
}

/// `HWLDFWordAccumulator`.
#[derive(Debug, Clone, Default)]
pub struct WordAccumulator {
    lines: Vec<String>,
    line: String,
    group: String,
    tag: String,
}

/// `HWLDFWordAccumulator::NBSP`.
pub const NBSP: &str = "&#160;";

impl WordAccumulator {
    fn flush_group(&mut self, new_tag: &str) {
        if !self.group.is_empty() {
            if self.tag == "mark" {
                self.line.push_str("<span class=\"diffchange\">");
                self.line.push_str(&self.group);
                self.line.push_str("</span>");
            } else {
                self.line.push_str(&self.group);
            }
        }
        self.group.clear();
        self.tag = new_tag.to_owned();
    }

    fn flush_line(&mut self, new_tag: &str) {
        self.flush_group(new_tag);
        let line = std::mem::take(&mut self.line);
        self.lines.push(if line.is_empty() {
            NBSP.to_owned()
        } else {
            line
        });
    }

    /// `addWords($words, $tag)`.
    pub fn add_words<S: AsRef<str>>(&mut self, words: &[S], tag: &str) {
        if tag != self.tag {
            self.flush_group(tag);
        }
        for word in words {
            let mut word = word.as_ref();
            if word.is_empty() {
                continue;
            }
            if let Some(rest) = word.strip_prefix('\n') {
                self.flush_line(tag);
                word = rest;
            }
            self.group.push_str(word);
        }
    }

    /// `getLines()`.
    pub fn lines(mut self) -> Vec<String> {
        self.flush_line("~done");
        self.lines
    }
}
