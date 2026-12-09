// Rupal Base: the rich text editor of `text_format` fields.
//
// The server writes the settings of each text format with an editor into the
// textarea's `data-r-editor` attribute (JSON: `src` of the ProseMirror bundle,
// `formats`, translated `strings`). This module loads the bundle on demand,
// builds a ProseMirror schema from the format's allowed HTML (so the editor can
// only produce allowed tags and attributes), a toolbar of labelled buttons with
// a roving tabindex, and keeps the textarea's value in sync. Without JS (or
// when the bundle fails to load) the textarea stays as it is.
//
// The format select (`[data-editor-for="<textarea id>"]`) switches the editor
// on and off, asking first when the field has content (Drupal's editor.js).
(function () {
  'use strict';
  var Rupal = window.Rupal = window.Rupal || { modules: [] };
  var loading = null;
  var counter = 0;

  function load(src) {
    if (window.ProseMirror) {
      return Promise.resolve(window.ProseMirror);
    }
    if (!loading) {
      loading = new Promise(function (resolve, reject) {
        var s = document.createElement('script');
        s.src = src;
        s.async = true;
        s.onload = function () { resolve(window.ProseMirror); };
        s.onerror = function () { loading = null; reject(new Error('editor bundle')); };
        document.head.appendChild(s);
      });
    }
    return loading;
  }

  // Elements that create the same mark (the lossless check compares names).
  var SYNONYMS = { b: 'strong', i: 'em', del: 's', strike: 's' };
  var URL_ATTRIBUTES = { href: 1, src: 1, cite: 1 };

  // ---------------------------------------------------------------------
  // Schema from the allowed HTML.

  // The attribute rule of `tag`: `null` (not allowed), `true` (any attribute:
  // a format without filter_html) or {attr: true | [values]}.
  function ruleOf(format, tag) {
    if (!format.allowed) {
      return true;
    }
    if (!Object.prototype.hasOwnProperty.call(format.allowed, tag)) {
      return null;
    }
    var r = format.allowed[tag];
    return Array.isArray(r) ? {} : r;
  }

  function attrAllowed(rule, name, value) {
    if (/^on/i.test(name) || name === 'style' && rule !== true) {
      return false;
    }
    if (URL_ATTRIBUTES[name] && /^\s*(javascript|vbscript|data):/i.test(value) && !(name === 'src' && /^\s*data:image\//i.test(value))) {
      return false;
    }
    if (rule === true) {
      return !/^on/i.test(name);
    }
    var r = rule[name];
    if (r === undefined) {
      Object.keys(rule).some(function (k) {
        if (k.slice(-1) === '*' && name.indexOf(k.slice(0, -1)) === 0) {
          r = rule[k];
          return true;
        }
        return false;
      });
    }
    if (r === true) {
      return true;
    }
    if (Array.isArray(r)) {
      return String(value).split(/\s+/).filter(Boolean).every(function (t) { return r.indexOf(t) !== -1; });
    }
    return false;
  }

  // The generic attributes of an element under `rule` (`skip`: attributes the
  // node keeps elsewhere).
  function attrsOf(dom, rule, skip) {
    var out = {};
    Array.prototype.forEach.call(dom.attributes, function (a) {
      var name = a.name.toLowerCase();
      if (skip && skip.indexOf(name) !== -1) {
        return;
      }
      if (attrAllowed(rule, name, a.value)) {
        out[name] = a.value;
      }
    });
    return out;
  }

  function buildSchema(PM, format) {
    var nodes = {};
    var marks = {};
    var has = function (tag) { return ruleOf(format, tag) !== null; };
    var generic = function (tag, spec) {
      var rule = ruleOf(format, tag) || {};
      spec.attrs = spec.attrs || {};
      spec.attrs.a = { default: {} };
      spec.parseDOM = spec.parseDOM || [{ tag: tag, getAttrs: function (dom) { return { a: attrsOf(dom, rule) }; } }];
      spec.toDOM = spec.toDOM || function (node) { return [tag, node.attrs.a, 0]; };
      return spec;
    };
    nodes.doc = { content: 'block+' };
    nodes.paragraph = generic('p', { content: 'inline*', group: 'block' });
    var levels = [1, 2, 3, 4, 5, 6].filter(function (l) { return has('h' + l); });
    if (levels.length) {
      nodes.heading = {
        attrs: { level: { default: levels[0] }, a: { default: {} } },
        content: 'inline*',
        group: 'block',
        defining: true,
        parseDOM: levels.map(function (l) {
          return { tag: 'h' + l, getAttrs: function (dom) { return { level: l, a: attrsOf(dom, ruleOf(format, 'h' + l)) }; } };
        }),
        toDOM: function (node) { return ['h' + node.attrs.level, node.attrs.a, 0]; }
      };
    }
    if (has('blockquote')) {
      nodes.blockquote = generic('blockquote', { content: 'block+', group: 'block', defining: true });
    }
    if (has('pre')) {
      var preRule = ruleOf(format, 'pre');
      nodes.code_block = {
        attrs: { language: { default: '' }, a: { default: {} } },
        content: 'text*',
        marks: '',
        group: 'block',
        code: true,
        defining: true,
        parseDOM: [{
          tag: 'pre',
          preserveWhitespace: 'full',
          getAttrs: function (dom) {
            var code = dom.querySelector('code');
            var m = code && /(?:^|\s)language-(\S+)/.exec(code.getAttribute('class') || '');
            return { language: m ? m[1] : '', a: attrsOf(dom, preRule) };
          }
        }],
        toDOM: function (node) {
          return ['pre', node.attrs.a, ['code', node.attrs.language ? { class: 'language-' + node.attrs.language } : {}, 0]];
        }
      };
    }
    if (has('hr')) {
      nodes.horizontal_rule = generic('hr', { group: 'block', toDOM: function (node) { return ['hr', node.attrs.a]; } });
    }
    var li = has('li');
    if (li && has('ul')) {
      nodes.bullet_list = generic('ul', { content: 'list_item+', group: 'block' });
    }
    if (li && has('ol')) {
      nodes.ordered_list = generic('ol', { content: 'list_item+', group: 'block' });
    }
    if (nodes.bullet_list || nodes.ordered_list) {
      nodes.list_item = generic('li', { content: 'paragraph block*', defining: true });
    }
    if (has('dl') && has('dt') && has('dd')) {
      nodes.description_list = generic('dl', { content: '(description_term | description_details)+', group: 'block' });
      nodes.description_term = generic('dt', { content: 'inline*' });
      nodes.description_details = generic('dd', { content: 'inline*' });
    }
    nodes.text = { group: 'inline' };
    if (has('img')) {
      var imgRule = ruleOf(format, 'img');
      nodes.image = {
        inline: true,
        group: 'inline',
        draggable: true,
        attrs: { a: { default: {} } },
        parseDOM: [{ tag: 'img[src]', getAttrs: function (dom) { return { a: attrsOf(dom, imgRule) }; } }],
        toDOM: function (node) { return ['img', node.attrs.a]; }
      };
    }
    if (has('br')) {
      nodes.hard_break = generic('br', { inline: true, group: 'inline', selectable: false, toDOM: function (node) { return ['br', node.attrs.a]; } });
    }
    var mark = function (name, tags, extra) {
      if (!has(tags[0])) {
        return;
      }
      var rule = ruleOf(format, tags[0]);
      var spec = extra || {};
      spec.attrs = { a: { default: {} } };
      spec.parseDOM = tags.map(function (t) {
        return {
          tag: t,
          getAttrs: function (dom) {
            if (t === 'b' && dom.style.fontWeight === 'normal') {
              return false;
            }
            return { a: attrsOf(dom, rule) };
          }
        };
      });
      spec.toDOM = function (m) { return [tags[0], m.attrs.a, 0]; };
      marks[name] = spec;
    };
    if (has('a')) {
      var aRule = ruleOf(format, 'a');
      marks.link = {
        attrs: { a: { default: {} } },
        inclusive: false,
        // A link whose href is not allowed (a `javascript:` URL) is text.
        parseDOM: [{
          tag: 'a[href]',
          getAttrs: function (dom) {
            var a = attrsOf(dom, aRule);
            return a.href === undefined ? false : { a: a };
          }
        }],
        toDOM: function (m) { return ['a', m.attrs.a, 0]; }
      };
    }
    mark('strong', ['strong', 'b']);
    mark('em', ['em', 'i']);
    mark('underline', ['u']);
    mark('strike', ['s', 'del', 'strike']);
    mark('code', ['code'], { excludes: '_' });
    mark('superscript', ['sup'], { excludes: 'subscript' });
    mark('subscript', ['sub'], { excludes: 'superscript' });
    mark('cite', ['cite']);
    return new PM.model.Schema({ nodes: nodes, marks: marks });
  }

  // ---------------------------------------------------------------------
  // HTML in and out.

  function parseHtml(html) {
    // An inert document: no script runs and no image loads while parsing.
    return new window.DOMParser().parseFromString('<body>' + (html || '') + '</body>', 'text/html').body;
  }

  // CKEditor 5's list output: `<li>text</li>` for an item of one paragraph
  // (and nested lists).
  function unwrapItems(root) {
    Array.prototype.forEach.call(root.querySelectorAll('li, dd'), function (li) {
      var first = li.firstElementChild;
      if (!first || first.tagName !== 'P' || first.attributes.length) {
        return;
      }
      var rest = Array.prototype.slice.call(li.children, 1);
      if (rest.some(function (c) { return c.tagName !== 'UL' && c.tagName !== 'OL'; })) {
        return;
      }
      while (first.firstChild) {
        li.insertBefore(first.firstChild, first);
      }
      li.removeChild(first);
    });
  }

  function isEmpty(doc) {
    return doc.childCount === 1 && doc.firstChild.isTextblock && doc.firstChild.content.size === 0 && !Object.keys(doc.firstChild.attrs.a || {}).length;
  }

  function serialize(ed, doc) {
    if (isEmpty(doc)) {
      return '';
    }
    var div = document.createElement('div');
    div.appendChild(ed.serializer.serializeFragment(doc.content));
    unwrapItems(div);
    return div.innerHTML;
  }

  // Element signatures (name and attributes) and the text of a tree: the
  // editor keeps a text when every element of the original is in its output.
  function signature(root) {
    var counts = {};
    Array.prototype.forEach.call(root.querySelectorAll('*'), function (el) {
      var name = el.tagName.toLowerCase();
      name = SYNONYMS[name] || name;
      var attrs = Array.prototype.map.call(el.attributes, function (a) { return a.name + '=' + a.value; }).sort();
      var key = name + '[' + attrs.join(' ') + ']';
      counts[key] = (counts[key] || 0) + 1;
    });
    // The text nodes, without the whitespace between blocks.
    var texts = [];
    var walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      if (walker.currentNode.nodeValue.trim() !== '') {
        texts.push(walker.currentNode.nodeValue);
      }
    }
    return { counts: counts, text: texts.join(' ').replace(/\s+/g, ' ').trim() };
  }

  function lossless(original, output) {
    var a = signature(parseHtml(original));
    var b = signature(parseHtml(output));
    if (a.text !== b.text) {
      return false;
    }
    return Object.keys(a.counts).every(function (k) { return (b.counts[k] || 0) >= a.counts[k]; });
  }

  // ---------------------------------------------------------------------
  // Commands.

  function markActive(state, type) {
    var s = state.selection;
    if (s.empty) {
      return !!type.isInSet(state.storedMarks || s.$from.marks());
    }
    return state.doc.rangeHasMark(s.from, s.to, type);
  }

  // The innermost ancestor node of the selection of one of `types`.
  function ancestor(state, types) {
    var $from = state.selection.$from;
    for (var d = $from.depth; d > 0; d--) {
      if (types.indexOf($from.node(d).type) !== -1) {
        return { node: $from.node(d), pos: $from.before(d), depth: d };
      }
    }
    return null;
  }

  function toggleList(ed, type) {
    var PM = ed.PM;
    var lists = [ed.schema.nodes.bullet_list, ed.schema.nodes.ordered_list].filter(Boolean);
    return function (state, dispatch) {
      var found = ancestor(state, lists);
      if (found && found.node.type === type) {
        return PM.schemaList.liftListItem(ed.schema.nodes.list_item)(state, dispatch);
      }
      if (found) {
        if (dispatch) {
          dispatch(state.tr.setNodeMarkup(found.pos, type, { a: {} }));
        }
        return true;
      }
      return PM.schemaList.wrapInList(type)(state, dispatch);
    };
  }

  function toggleWrap(ed, type) {
    return function (state, dispatch) {
      if (ancestor(state, [type])) {
        return ed.PM.commands.lift(state, dispatch);
      }
      return ed.PM.commands.wrapIn(type)(state, dispatch);
    };
  }

  function setBlock(ed, value) {
    var nodes = ed.schema.nodes;
    return function (state, dispatch) {
      if (value === 'p') {
        return ed.PM.commands.setBlockType(nodes.paragraph)(state, dispatch);
      }
      if (value === 'pre') {
        var inCode = state.selection.$from.parent.type === nodes.code_block;
        return ed.PM.commands.setBlockType(inCode ? nodes.paragraph : nodes.code_block)(state, dispatch);
      }
      return ed.PM.commands.setBlockType(nodes.heading, { level: Number(value), a: {} })(state, dispatch);
    };
  }

  function removeFormat(ed) {
    return function (state, dispatch) {
      var s = state.selection;
      if (s.empty) {
        return false;
      }
      if (dispatch) {
        var tr = state.tr;
        Object.keys(ed.schema.marks).forEach(function (name) {
          if (name !== 'link') {
            tr.removeMark(s.from, s.to, ed.schema.marks[name]);
          }
        });
        dispatch(tr);
      }
      return true;
    };
  }

  function insertNode(type) {
    return function (state, dispatch) {
      if (dispatch) {
        dispatch(state.tr.replaceSelectionWith(type.create()).scrollIntoView());
      }
      return true;
    };
  }

  // The range of the link mark around the cursor (or the selection) and the
  // mark.
  function linkRange(state, type) {
    var s = state.selection;
    if (!s.empty) {
      var found = null;
      state.doc.nodesBetween(s.from, s.to, function (node) {
        found = found || type.isInSet(node.marks);
      });
      return { from: s.from, to: s.to, mark: found };
    }
    var $pos = s.$from;
    var mark = type.isInSet($pos.marks()) ||
      ($pos.nodeBefore && type.isInSet($pos.nodeBefore.marks)) ||
      ($pos.nodeAfter && type.isInSet($pos.nodeAfter.marks));
    if (!mark) {
      return null;
    }
    var start = $pos.start();
    var runs = [];
    var run = null;
    $pos.parent.forEach(function (node, offset) {
      var from = start + offset;
      if (mark.isInSet(node.marks)) {
        if (run && run.to === from) {
          run.to = from + node.nodeSize;
        } else {
          run = { from: from, to: from + node.nodeSize };
          runs.push(run);
        }
      } else {
        run = null;
      }
    });
    var hit = runs.filter(function (r) { return r.from <= $pos.pos && r.to >= $pos.pos; })[0];
    return hit ? { from: hit.from, to: hit.to, mark: mark } : null;
  }

  // ---------------------------------------------------------------------
  // Toolbar.

  var ICONS = {
    bold: '<path d="M6 4h5a3.5 3.5 0 0 1 0 7H6zM6 11h6a3.5 3.5 0 0 1 0 7H6z" stroke-width="2.2"/>',
    italic: '<path d="M10 4h6M4 18h6M13 4 9 18"/>',
    underline: '<path d="M6 4v6a4 4 0 0 0 8 0V4M5 18h10"/>',
    strike: '<path d="M4 11h12M14 6.5C13.4 5 12 4 10 4 7.5 4 6 5.3 6 7c0 3.5 8 2.5 8 6.5 0 1.9-1.7 3.5-4.2 3.5-2.2 0-3.6-1-4.3-2.6"/>',
    superscript: '<path d="m3 7 8 10M11 7l-8 10M14 4.5a1.8 1.8 0 1 1 3 1.4L14 9h3.5"/>',
    subscript: '<path d="m3 4 8 10M11 4 3 14M14 13.5a1.8 1.8 0 1 1 3 1.4L14 18h3.5"/>',
    code: '<path d="m7 5-5 6 5 6M13 5l5 6-5 6"/>',
    removeFormat: '<path d="M4 4h10M9 4 7 16M3 17 17 3M12 12l5 5"/>',
    link: '<path d="M8.5 11.5a3.5 3.5 0 0 0 5 0l2.5-2.5a3.5 3.5 0 0 0-5-5L10 5M11.5 8.5a3.5 3.5 0 0 0-5 0L4 11a3.5 3.5 0 0 0 5 5l1-1"/>',
    bulletList: '<path d="M8 5h9M8 10h9M8 15h9"/><circle cx="4" cy="5" r="1.2" fill="currentColor"/><circle cx="4" cy="10" r="1.2" fill="currentColor"/><circle cx="4" cy="15" r="1.2" fill="currentColor"/>',
    orderedList: '<path d="M8 5h9M8 10h9M8 15h9M3 3.5 4.5 3v4M3 9h2l-2 3h2M3 14h2v1.2H4h1V17H3"/>',
    blockquote: '<path d="M4 9.5C4 7 5.5 5.5 7.5 5M4 9.5h3.5V14H4zM11 9.5C11 7 12.5 5.5 14.5 5M11 9.5h3.5V14H11z"/>',
    codeBlock: '<rect x="2.5" y="3.5" width="15" height="13" rx="1.5"/><path d="m8 8-2.5 2L8 12M12 8l2.5 2-2.5 2"/>',
    horizontalRule: '<path d="M3 10h14M5 5h10M5 15h10" stroke-dasharray="0"/>',
    image: '<rect x="2.5" y="3.5" width="15" height="13" rx="1.5"/><circle cx="7" cy="8" r="1.5"/><path d="m2.5 14 4.5-4 3.5 3 2.5-2 4.5 4"/>',
    source: '<path d="m6 6-4 4 4 4M14 6l4 4-4 4M11.5 4l-3 12"/>',
    undo: '<path d="M7 5 3 9l4 4M3 9h9a5 5 0 0 1 0 10H9"/>',
    redo: '<path d="m13 5 4 4-4 4M17 9H8a5 5 0 0 0 0 10h3"/>'
  };

  function icon(name) {
    return '<svg aria-hidden="true" focusable="false" viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">' + (ICONS[name] || '') + '</svg>';
  }

  function shortcut(name) {
    var mac = /Mac|iP(hone|ad)/.test(navigator.platform || '');
    var mod = mac ? '⌘' : 'Ctrl+';
    return { bold: mod + 'B', italic: mod + 'I', underline: mod + 'U', link: mod + 'K', undo: mod + 'Z', redo: mac ? '⇧⌘Z' : 'Ctrl+Y', code: mod + '`' }[name];
  }

  function buildToolbar(ed) {
    var bar = document.createElement('div');
    bar.className = 'r-editor__toolbar';
    bar.setAttribute('role', 'toolbar');
    bar.setAttribute('aria-label', ed.strings.toolbar);
    bar.setAttribute('aria-controls', ed.contentId);
    ed.controls = [];
    var group = null;
    var newGroup = function () {
      group = document.createElement('div');
      group.className = 'r-editor__group';
      bar.appendChild(group);
    };
    newGroup();
    ed.format.toolbar.forEach(function (name) {
      if (name === '|') {
        newGroup();
        return;
      }
      var control;
      if (name === 'heading') {
        control = document.createElement('select');
        control.className = 'r-editor__select';
        control.setAttribute('aria-label', ed.strings.heading);
        var add = function (value, label) {
          var o = document.createElement('option');
          o.value = value;
          o.textContent = label;
          control.appendChild(o);
        };
        add('p', ed.strings.paragraph);
        ed.format.headings.forEach(function (l) {
          if (ed.schema.nodes.heading && ruleOf(ed.format, 'h' + l) !== null) {
            add(String(l), Rupal.t(ed.strings.headingLevel, { '@level': l }));
          }
        });
        control.addEventListener('change', function () {
          run(ed, setBlock(ed, control.value));
        });
      } else {
        control = document.createElement('button');
        control.type = 'button';
        control.className = 'r-editor__button r-editor__button--' + name;
        var label = ed.strings[name] || name;
        control.setAttribute('aria-label', label);
        var keys = shortcut(name);
        control.title = keys ? label + ' (' + keys + ')' : label;
        control.innerHTML = icon(name);
        if (name !== 'undo' && name !== 'redo' && name !== 'removeFormat' && name !== 'horizontalRule' && name !== 'image') {
          control.setAttribute('aria-pressed', 'false');
        }
        control.addEventListener('mousedown', function (e) { e.preventDefault(); });
        control.addEventListener('click', function () {
          if (control.getAttribute('aria-disabled') === 'true') {
            return;
          }
          command(ed, name);
        });
      }
      control.setAttribute('data-r-editor-command', name);
      control.tabIndex = -1;
      group.appendChild(control);
      ed.controls.push(control);
    });
    if (ed.controls.length) {
      ed.controls[0].tabIndex = 0;
    }
    bar.addEventListener('keydown', function (e) {
      var i = ed.controls.indexOf(document.activeElement);
      if (i === -1) {
        return;
      }
      var next = null;
      if (e.key === 'ArrowRight') {
        next = (i + 1) % ed.controls.length;
      } else if (e.key === 'ArrowLeft') {
        next = (i - 1 + ed.controls.length) % ed.controls.length;
      } else if (e.key === 'Home') {
        next = 0;
      } else if (e.key === 'End') {
        next = ed.controls.length - 1;
      } else if (e.key === 'Escape') {
        e.preventDefault();
        focusContent(ed);
        return;
      }
      if (next !== null) {
        e.preventDefault();
        ed.controls[i].tabIndex = -1;
        ed.controls[next].tabIndex = 0;
        ed.controls[next].focus();
      }
    });
    bar.addEventListener('focusin', function (e) {
      if (ed.controls.indexOf(e.target) !== -1) {
        ed.controls.forEach(function (c) { c.tabIndex = c === e.target ? 0 : -1; });
      }
    });
    return bar;
  }

  function buildLinkPanel(ed) {
    var panel = document.createElement('div');
    panel.className = 'r-editor__link';
    panel.hidden = true;
    var id = ed.contentId + '-link';
    panel.innerHTML = '<label class="r-editor__link-label" for="' + id + '"></label>' +
      '<input class="r-editor__link-input r-input" type="url" id="' + id + '" autocomplete="off">' +
      '<button type="button" class="r-button r-button--small r-button--primary" data-r-link="apply"></button>' +
      '<button type="button" class="r-button r-button--small" data-r-link="remove"></button>' +
      '<button type="button" class="r-button r-button--small" data-r-link="cancel"></button>';
    panel.querySelector('label').textContent = ed.strings.linkUrl;
    panel.querySelector('[data-r-link="apply"]').textContent = ed.strings.linkApply;
    panel.querySelector('[data-r-link="remove"]').textContent = ed.strings.linkRemove;
    panel.querySelector('[data-r-link="cancel"]').textContent = ed.strings.cancel;
    var input = panel.querySelector('input');
    panel.addEventListener('click', function (e) {
      var action = e.target.getAttribute && e.target.getAttribute('data-r-link');
      if (action === 'apply') {
        applyLink(ed, input.value.trim());
      } else if (action === 'remove') {
        applyLink(ed, '');
      } else if (action === 'cancel') {
        closeLink(ed);
      }
    });
    input.addEventListener('keydown', function (e) {
      if (e.key === 'Enter') {
        e.preventDefault();
        applyLink(ed, input.value.trim());
      } else if (e.key === 'Escape') {
        e.preventDefault();
        closeLink(ed);
      }
    });
    return panel;
  }

  // ---------------------------------------------------------------------
  // Image upload: the file goes to the
  // format's upload route (`ckeditor5.upload_image`, CSRF token in the URL)
  // as `upload`; the answer's URL and file UUID become an `<img>` with
  // `data-entity-type="file"` (the server's `editor_file_reference` filter
  // and file usage read them), with the alternative text from the panel and
  // the image's natural size.

  function buildImagePanel(ed) {
    var panel = document.createElement('div');
    panel.className = 'r-editor__image';
    panel.hidden = true;
    var id = ed.contentId + '-alt';
    panel.innerHTML = '<input type="file" class="r-editor__file" tabindex="-1" aria-hidden="true">' +
      '<label class="r-editor__image-label" for="' + id + '"></label>' +
      '<input class="r-editor__image-input r-input" type="text" id="' + id + '" autocomplete="off" aria-describedby="' + id + '-help">' +
      '<button type="button" class="r-button r-button--small r-button--primary" data-r-image="insert"></button>' +
      '<button type="button" class="r-button r-button--small" data-r-image="cancel"></button>' +
      '<p class="r-editor__image-help" id="' + id + '-help"></p>';
    panel.querySelector('label').textContent = ed.strings.imageAlt;
    panel.querySelector('.r-editor__image-help').textContent = ed.strings.imageAltHelp;
    panel.querySelector('[data-r-image="insert"]').textContent = ed.strings.imageInsert;
    panel.querySelector('[data-r-image="cancel"]').textContent = ed.strings.cancel;
    var file = panel.querySelector('input[type="file"]');
    file.hidden = true;
    if (ed.format.imageUpload) {
      file.accept = ed.format.imageUpload.accept || 'image/*';
    }
    file.addEventListener('change', function () {
      if (file.files && file.files[0]) {
        uploadImage(ed, file.files[0]);
      }
      file.value = '';
    });
    var alt = panel.querySelector('#' + CSS.escape(id));
    panel.addEventListener('click', function (e) {
      var action = e.target.getAttribute && e.target.getAttribute('data-r-image');
      if (action === 'insert') {
        insertImage(ed, alt.value.trim());
      } else if (action === 'cancel') {
        closeImage(ed);
      }
    });
    alt.addEventListener('keydown', function (e) {
      if (e.key === 'Enter') {
        e.preventDefault();
        insertImage(ed, alt.value.trim());
      } else if (e.key === 'Escape') {
        e.preventDefault();
        closeImage(ed);
      }
    });
    return panel;
  }

  function openImage(ed) {
    if (!ed.imagePanel || ed.source || !ed.schema.nodes.image) {
      return false;
    }
    ed.imagePanel.querySelector('input[type="file"]').click();
    return true;
  }

  function uploadImage(ed, file) {
    var data = new FormData();
    data.append('upload', file, file.name);
    notice(ed, ed.strings.imageUploading);
    fetch(ed.format.imageUpload.url, {
      method: 'POST',
      body: data,
      credentials: 'same-origin',
      headers: { Accept: 'application/json' }
    }).then(function (response) {
      if (response.status !== 201) {
        throw new Error(String(response.status));
      }
      return response.json();
    }).then(function (result) {
      notice(ed, '');
      // The natural size of the uploaded image (`width`/`height`, which
      // `filter_image_lazy_load` needs).
      var probe = new Image();
      probe.onload = function () {
        openAlt(ed, result, probe.naturalWidth, probe.naturalHeight);
      };
      probe.onerror = function () {
        openAlt(ed, result, 0, 0);
      };
      probe.src = result.url;
    }).catch(function () {
      notice(ed, ed.strings.imageFailed);
    });
  }

  function openAlt(ed, result, width, height) {
    ed.pendingImage = { result: result, width: width, height: height };
    ed.imagePanel.hidden = false;
    var alt = ed.imagePanel.querySelector('input[type="text"]');
    alt.value = '';
    alt.focus();
  }

  function closeImage(ed) {
    ed.pendingImage = null;
    ed.imagePanel.hidden = true;
    focusContent(ed);
  }

  function insertImage(ed, altText) {
    var pending = ed.pendingImage;
    if (!pending) {
      closeImage(ed);
      return;
    }
    var rule = ruleOf(ed.format, 'img');
    var candidate = {
      src: pending.result.url,
      alt: altText,
      'data-entity-uuid': pending.result.uuid,
      'data-entity-type': pending.result.entity_type || 'file'
    };
    if (pending.width && pending.height) {
      candidate.width = String(pending.width);
      candidate.height = String(pending.height);
    }
    var a = {};
    Object.keys(candidate).forEach(function (name) {
      if (attrAllowed(rule, name, candidate[name])) {
        a[name] = candidate[name];
      }
    });
    var node = ed.schema.nodes.image.create({ a: a });
    ed.view.dispatch(ed.view.state.tr.replaceSelectionWith(node).scrollIntoView());
    closeImage(ed);
  }

  function openLink(ed) {
    var type = ed.schema.marks.link;
    if (!type || ed.source) {
      return false;
    }
    var range = linkRange(ed.view.state, type);
    var current = range && range.mark ? range.mark.attrs.a.href || '' : '';
    ed.linkPanel.hidden = false;
    ed.linkPanel.querySelector('[data-r-link="remove"]').hidden = !current;
    var input = ed.linkPanel.querySelector('input');
    input.value = current || '';
    input.focus();
    return true;
  }

  function closeLink(ed) {
    ed.linkPanel.hidden = true;
    focusContent(ed);
  }

  function applyLink(ed, href) {
    var state = ed.view.state;
    var type = ed.schema.marks.link;
    var range = linkRange(state, type) || { from: state.selection.from, to: state.selection.to };
    var tr = state.tr;
    if (!href) {
      tr.removeMark(range.from, range.to, type);
    } else {
      var a = {};
      if (range.mark) {
        Object.keys(range.mark.attrs.a).forEach(function (k) { a[k] = range.mark.attrs.a[k]; });
      }
      a.href = href;
      if (!attrAllowed(ruleOf(ed.format, 'a'), 'href', href)) {
        closeLink(ed);
        return;
      }
      if (range.from === range.to) {
        tr.insert(range.from, ed.schema.text(href, [type.create({ a: a })]));
      } else {
        tr.removeMark(range.from, range.to, type).addMark(range.from, range.to, type.create({ a: a }));
      }
    }
    ed.view.dispatch(tr.scrollIntoView());
    closeLink(ed);
  }

  function command(ed, name) {
    var m = ed.schema.marks;
    var n = ed.schema.nodes;
    var PM = ed.PM;
    switch (name) {
      case 'bold': return run(ed, PM.commands.toggleMark(m.strong));
      case 'italic': return run(ed, PM.commands.toggleMark(m.em));
      case 'underline': return run(ed, PM.commands.toggleMark(m.underline));
      case 'strike': return run(ed, PM.commands.toggleMark(m.strike));
      case 'superscript': return run(ed, PM.commands.toggleMark(m.superscript));
      case 'subscript': return run(ed, PM.commands.toggleMark(m.subscript));
      case 'code': return run(ed, PM.commands.toggleMark(m.code));
      case 'removeFormat': return run(ed, removeFormat(ed));
      case 'link': return openLink(ed);
      case 'bulletList': return run(ed, toggleList(ed, n.bullet_list));
      case 'orderedList': return run(ed, toggleList(ed, n.ordered_list));
      case 'blockquote': return run(ed, toggleWrap(ed, n.blockquote));
      case 'codeBlock': return run(ed, setBlock(ed, 'pre'));
      case 'horizontalRule': return run(ed, insertNode(n.horizontal_rule));
      case 'image': return openImage(ed);
      case 'undo': return run(ed, PM.history.undo);
      case 'redo': return run(ed, PM.history.redo);
      case 'source': return toggleSource(ed);
      default: return false;
    }
  }

  function run(ed, cmd) {
    if (ed.source) {
      return false;
    }
    var done = cmd(ed.view.state, ed.view.dispatch, ed.view);
    ed.view.focus();
    return done;
  }

  // aria-pressed / aria-disabled / the heading select after each change.
  function updateToolbar(ed) {
    if (!ed.view) {
      return;
    }
    var state = ed.view.state;
    var m = ed.schema.marks;
    var n = ed.schema.nodes;
    var parent = state.selection.$from.parent;
    var lists = [n.bullet_list, n.ordered_list].filter(Boolean);
    var list = ancestor(state, lists);
    ed.controls.forEach(function (c) {
      var name = c.getAttribute('data-r-editor-command');
      var pressed = null;
      var enabled = true;
      switch (name) {
        case 'bold': pressed = markActive(state, m.strong); break;
        case 'italic': pressed = markActive(state, m.em); break;
        case 'underline': pressed = markActive(state, m.underline); break;
        case 'strike': pressed = markActive(state, m.strike); break;
        case 'superscript': pressed = markActive(state, m.superscript); break;
        case 'subscript': pressed = markActive(state, m.subscript); break;
        case 'code': pressed = markActive(state, m.code); break;
        case 'link': pressed = markActive(state, m.link); break;
        case 'bulletList': pressed = !!list && list.node.type === n.bullet_list; break;
        case 'orderedList': pressed = !!list && list.node.type === n.ordered_list; break;
        case 'blockquote': pressed = !!ancestor(state, [n.blockquote]); break;
        case 'codeBlock': pressed = parent.type === n.code_block; break;
        case 'undo': enabled = ed.PM.history.undoDepth(state) > 0; break;
        case 'redo': enabled = ed.PM.history.redoDepth(state) > 0; break;
        case 'source': pressed = ed.source; break;
        case 'heading':
          c.value = parent.type === n.heading ? String(parent.attrs.level) : 'p';
          c.disabled = ed.source;
          return;
        default: break;
      }
      if (ed.source && name !== 'source') {
        enabled = false;
        pressed = pressed === null ? null : false;
      }
      if (pressed !== null) {
        c.setAttribute('aria-pressed', pressed ? 'true' : 'false');
      }
      c.setAttribute('aria-disabled', enabled ? 'false' : 'true');
    });
  }

  function focusContent(ed) {
    if (ed.source) {
      ed.textarea.focus();
    } else if (ed.view) {
      ed.view.focus();
    }
  }

  // ---------------------------------------------------------------------
  // Source mode.

  function notice(ed, text) {
    ed.notice.textContent = text || '';
    ed.notice.hidden = !text;
  }

  function setSource(ed, on) {
    ed.source = on;
    ed.root.classList.toggle('r-editor--source', on);
    ed.content.hidden = on;
    ed.textarea.hidden = !on;
    ed.linkPanel.hidden = true;
    if (ed.imagePanel) {
      ed.imagePanel.hidden = true;
    }
    updateToolbar(ed);
  }

  function toggleSource(ed) {
    if (!ed.source) {
      sync(ed);
      setSource(ed, true);
      notice(ed, '');
      Rupal.announce(ed.strings.sourceMode);
      ed.textarea.focus();
      return true;
    }
    var html = ed.textarea.value;
    var doc = parseDoc(ed, html);
    if (!lossless(html, serialize(ed, doc))) {
      notice(ed, ed.strings.sourceOnly);
      ed.textarea.focus();
      return false;
    }
    notice(ed, '');
    ed.view.updateState(newState(ed, doc));
    ed.dirty = false;
    setSource(ed, false);
    Rupal.announce(ed.strings.editorMode);
    ed.view.focus();
    return true;
  }

  // ---------------------------------------------------------------------
  // Attach and detach.

  function parseDoc(ed, html) {
    return ed.parser.parse(parseHtml(html));
  }

  function newState(ed, doc) {
    var PM = ed.PM;
    var n = ed.schema.nodes;
    var m = ed.schema.marks;
    var keys = {
      'Mod-z': PM.history.undo,
      'Mod-y': PM.history.redo,
      'Shift-Mod-z': PM.history.redo,
      'Mod-k': function () { return openLink(ed); },
      'Alt-F10': function () {
        var c = ed.controls.filter(function (x) { return x.tabIndex === 0; })[0] || ed.controls[0];
        if (c) {
          c.focus();
        }
        return true;
      }
    };
    if (m.strong) { keys['Mod-b'] = PM.commands.toggleMark(m.strong); }
    if (m.em) { keys['Mod-i'] = PM.commands.toggleMark(m.em); }
    if (m.underline) { keys['Mod-u'] = PM.commands.toggleMark(m.underline); }
    if (m.code) { keys['Mod-`'] = PM.commands.toggleMark(m.code); }
    if (n.list_item) {
      keys.Enter = PM.schemaList.splitListItem(n.list_item);
      keys['Mod-['] = PM.schemaList.liftListItem(n.list_item);
      keys['Mod-]'] = PM.schemaList.sinkListItem(n.list_item);
    }
    if (n.hard_break) {
      keys['Shift-Enter'] = function (state, dispatch) {
        if (dispatch) {
          dispatch(state.tr.replaceSelectionWith(n.hard_break.create()).scrollIntoView());
        }
        return true;
      };
    }
    return PM.state.EditorState.create({
      doc: doc,
      plugins: [
        PM.history.history(),
        PM.keymap.keymap(keys),
        PM.keymap.keymap(PM.commands.baseKeymap),
        new PM.state.Plugin({ view: function () { return { update: function () { updateToolbar(ed); } }; } })
      ]
    });
  }

  // The textarea gets the editor's HTML once the document changed; an
  // unchanged text keeps its original markup (whitespace, attribute order).
  function sync(ed) {
    if (!ed.view || ed.source || !ed.dirty) {
      return;
    }
    var html = serialize(ed, ed.view.state.doc);
    if (ed.textarea.value !== html) {
      ed.textarea.value = html;
      ed.textarea.dispatchEvent(new Event('input', { bubbles: true }));
    }
  }

  function attach(PM, textarea, settings, formatId) {
    var format = settings.formats[formatId];
    var ed = {
      PM: PM,
      textarea: textarea,
      format: format,
      strings: settings.strings,
      source: false,
      contentId: 'r-editor-' + (++counter)
    };
    ed.schema = buildSchema(PM, format);
    ed.parser = PM.model.DOMParser.fromSchema(ed.schema);
    ed.serializer = PM.model.DOMSerializer.fromSchema(ed.schema);
    ed.root = document.createElement('div');
    ed.root.className = 'r-editor';
    ed.root.setAttribute('data-r-editor-format', formatId);
    ed.root.appendChild(buildToolbar(ed));
    ed.linkPanel = buildLinkPanel(ed);
    ed.root.appendChild(ed.linkPanel);
    if (format.imageUpload && format.toolbar.indexOf('image') !== -1) {
      ed.imagePanel = buildImagePanel(ed);
      ed.root.appendChild(ed.imagePanel);
    }
    ed.notice = document.createElement('p');
    ed.notice.className = 'r-editor__notice';
    ed.notice.setAttribute('role', 'status');
    ed.notice.hidden = true;
    ed.root.appendChild(ed.notice);
    ed.content = document.createElement('div');
    ed.content.className = 'r-editor__content';
    ed.root.appendChild(ed.content);
    textarea.parentNode.insertBefore(ed.root, textarea);

    var label = textarea.id ? document.querySelector('label[for="' + CSS.escape(textarea.id) + '"]') : null;
    if (label && !label.id) {
      label.id = textarea.id + '-label';
    }
    // A hidden required textarea would block the form (the browser cannot
    // focus it to report an empty value): the requirement moves to
    // `aria-required` (also what states.js sets), the server validates.
    var moveRequired = function () {
      if (textarea.hasAttribute('required')) {
        textarea.removeAttribute('required');
        textarea.setAttribute('aria-required', 'true');
      }
    };
    moveRequired();
    var rows = Number(textarea.getAttribute('rows')) || 5;
    var original = textarea.value;
    var doc = parseDoc(ed, original);
    var keeps = lossless(original, serialize(ed, doc));
    var ariaAttrs = function () {
      var a = {
        id: ed.contentId,
        role: 'textbox',
        'aria-multiline': 'true',
        class: 'r-editor__area',
        style: 'min-height:' + (rows * 1.5) + 'em'
      };
      if (label) {
        a['aria-labelledby'] = label.id;
      } else {
        a['aria-label'] = ed.strings.editor;
      }
      if (textarea.getAttribute('aria-describedby')) {
        a['aria-describedby'] = textarea.getAttribute('aria-describedby');
      }
      if (textarea.getAttribute('aria-required') === 'true') {
        a['aria-required'] = 'true';
      }
      if (textarea.getAttribute('aria-invalid') === 'true' || textarea.classList.contains('error')) {
        a['aria-invalid'] = 'true';
      }
      if (textarea.disabled) {
        a['aria-disabled'] = 'true';
      }
      return a;
    };
    ed.view = new PM.view.EditorView(ed.content, {
      state: newState(ed, doc),
      attributes: ariaAttrs,
      editable: function () { return !textarea.disabled && !textarea.readOnly; },
      dispatchTransaction: function (tr) {
        ed.view.updateState(ed.view.state.apply(tr));
        if (tr.docChanged) {
          ed.dirty = true;
          sync(ed);
        }
      }
    });
    if (label) {
      ed.onLabel = function (e) {
        e.preventDefault();
        focusContent(ed);
      };
      label.addEventListener('click', ed.onLabel);
      ed.label = label;
    }
    // `#states`: disabled and required follow the textarea.
    ed.observer = new MutationObserver(function () {
      moveRequired();
      ed.view.setProps({ attributes: ariaAttrs });
      ed.root.classList.toggle('r-editor--disabled', textarea.disabled);
    });
    ed.observer.observe(textarea, { attributes: true, attributeFilter: ['disabled', 'required', 'aria-required', 'readonly', 'aria-invalid', 'class'] });
    textarea.classList.add('r-editor__source');
    textarea.setAttribute('data-editor-active-text-format', formatId);
    if (keeps) {
      setSource(ed, false);
    } else {
      setSource(ed, true);
      notice(ed, ed.strings.sourceOnly);
    }
    updateToolbar(ed);
    textarea.rupalEditor = ed;
    return ed;
  }

  function detach(textarea) {
    var ed = textarea.rupalEditor;
    if (!ed) {
      return;
    }
    sync(ed);
    ed.observer.disconnect();
    if (ed.label) {
      ed.label.removeEventListener('click', ed.onLabel);
    }
    ed.view.destroy();
    ed.root.parentNode.removeChild(ed.root);
    textarea.hidden = false;
    if (textarea.getAttribute('aria-required') === 'true') {
      textarea.setAttribute('required', 'required');
    }
    textarea.classList.remove('r-editor__source');
    delete textarea.rupalEditor;
  }

  // ---------------------------------------------------------------------
  // The format select.

  function confirmChange(settings, select, done) {
    var strings = settings.strings;
    var option = select.options ? select.options[select.selectedIndex] : null;
    var dialog = document.createElement('dialog');
    var id = 'r-editor-confirm-' + (++counter);
    dialog.className = 'r-dialog r-dialog--modal r-editor__confirm';
    dialog.setAttribute('aria-labelledby', id);
    dialog.innerHTML = '<div class="r-dialog__header"><h2 class="r-dialog__title" id="' + id + '"></h2></div>' +
      '<div class="r-dialog__content"><p></p><p></p><div class="r-editor__confirm-actions">' +
      '<button type="button" class="r-button r-button--primary" data-r-choice="continue"></button> ' +
      '<button type="button" class="r-button" data-r-choice="cancel"></button></div></div>';
    dialog.querySelector('h2').textContent = strings.changeFormatTitle;
    var ps = dialog.querySelectorAll('p');
    var em = document.createElement('em');
    em.className = 'placeholder';
    em.textContent = option ? option.textContent : select.value;
    var parts = strings.changeFormat.split('%text_format');
    ps[0].appendChild(document.createTextNode(parts[0]));
    ps[0].appendChild(em);
    ps[0].appendChild(document.createTextNode(parts.slice(1).join('%text_format')));
    ps[1].textContent = strings.changeFormatSave;
    dialog.querySelector('[data-r-choice="continue"]').textContent = strings.continue;
    dialog.querySelector('[data-r-choice="cancel"]').textContent = strings.cancel;
    var answered = false;
    var answer = function (ok) {
      if (answered) {
        return;
      }
      answered = true;
      if (dialog.open) {
        dialog.close();
      }
      if (dialog.parentNode) {
        dialog.parentNode.removeChild(dialog);
      }
      done(ok);
      select.focus();
    };
    dialog.addEventListener('click', function (e) {
      var choice = e.target.getAttribute && e.target.getAttribute('data-r-choice');
      if (choice) {
        answer(choice === 'continue');
      }
    });
    dialog.addEventListener('cancel', function (e) {
      e.preventDefault();
      answer(false);
    });
    document.body.appendChild(dialog);
    dialog.showModal();
    dialog.querySelector('[data-r-choice="continue"]').focus();
  }

  function setup(textarea) {
    var settings;
    try {
      settings = JSON.parse(textarea.getAttribute('data-r-editor'));
    } catch (e) {
      return;
    }
    if (!settings || !settings.formats || !settings.src) {
      return;
    }
    var select = textarea.id ? document.querySelector('[data-editor-for="' + CSS.escape(textarea.id) + '"]') : null;
    var current = select ? select.value : Object.keys(settings.formats)[0];
    var active = null;
    var activate = function (formatId) {
      if (!settings.formats[formatId]) {
        textarea.setAttribute('data-editor-active-text-format', formatId);
        return Promise.resolve();
      }
      return load(settings.src).then(function (PM) {
        if (active === formatId && !textarea.rupalEditor) {
          attach(PM, textarea, settings, formatId);
        }
      }, function () { /* The textarea stays usable. */ });
    };
    active = current;
    activate(current);
    if (select && select.tagName === 'SELECT') {
      select.addEventListener('change', function () {
        var next = select.value;
        if (next === active) {
          return;
        }
        var previous = active;
        var change = function () {
          detach(textarea);
          active = next;
          activate(next);
        };
        if (settings.formats[next] && textarea.value !== '') {
          confirmChange(settings, select, function (ok) {
            if (ok) {
              change();
            } else {
              select.value = previous;
            }
          });
        } else {
          change();
        }
      });
    }
  }

  Rupal.editor = {
    attach: attach,
    detach: detach,
    lossless: lossless,
    // The HTML of the editor's document (what a change would write).
    html: function (textarea) {
      var ed = textarea.rupalEditor;
      return ed ? serialize(ed, ed.view.state.doc) : null;
    }
  };

  Rupal.modules.push(function editor(root) {
    Rupal.once('editor', Rupal.find(root, 'textarea[data-r-editor]'), setup);
  });

  // Keep the value when a form is sent while the editor has focus.
  document.addEventListener('submit', function (e) {
    Array.prototype.forEach.call(e.target.querySelectorAll ? e.target.querySelectorAll('textarea') : [], function (t) {
      if (t.rupalEditor) {
        sync(t.rupalEditor);
      }
    });
  }, true);
})();
