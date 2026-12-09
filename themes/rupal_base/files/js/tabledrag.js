// Rupal Base: draggable table rows. Rupal's own implementation of the `#tabledrag` options of a
// table (`data-r-tabledrag`, JSON: group => list of {target, source,
// relationship, action, hidden, limit}).
//
// Without JS the table shows its weight (and parent) fields and works as a
// form. With JS each draggable row (`tr.draggable`) gets a handle button:
// drag it with a pointer, or focus it and use the arrow keys (Up/Down
// move the row and its children, Left/Right change the depth of tree
// rows). After a move the fields of the groups are updated:
//
// - `order`: the rows of one sibling group get ascending weights;
// - `match` + `parent`: the field takes the `source` field of the parent row;
// - `match` + `sibling`: the field takes the value of a neighbour row of the
//   same section (between non-draggable rows), or the region named by the
//   section's title row (`region-title-<region>`);
// - `depth`: the field takes the row's depth.
//
// Fields of groups with `hidden` are hidden; "Show row weights" shows them
// (remembered in localStorage).
(function () {
  'use strict';

  var Rupal = window.Rupal = window.Rupal || { modules: [] };
  var STORE = 'rupal.tabledrag.showWeights';
  var INDENT = 24;

  function showWeights() {
    try {
      return window.localStorage.getItem(STORE) === '1';
    } catch (e) {
      return false;
    }
  }
  function setShowWeights(on) {
    try {
      window.localStorage.setItem(STORE, on ? '1' : '0');
    } catch (e) {
      // Private mode: the choice lasts for this page.
    }
  }

  function rows(table) {
    return Array.prototype.slice.call(table.querySelectorAll('tbody > tr'));
  }
  function isDraggable(tr) {
    return tr.classList.contains('draggable');
  }
  function depthOf(tr) {
    var cell = tr.querySelector('td');
    return cell ? cell.querySelectorAll('.js-indentation, .indentation').length : 0;
  }
  function setDepth(tr, depth) {
    var cell = tr.querySelector('td');
    var current = cell.querySelectorAll('.js-indentation, .indentation');
    var n = current.length;
    while (n > depth) {
      current[n - 1].remove();
      n -= 1;
    }
    var handle = cell.querySelector('.r-tabledrag-handle');
    while (n < depth) {
      var div = document.createElement('div');
      div.className = 'js-indentation indentation';
      div.innerHTML = '&nbsp;';
      if (handle) {
        handle.before(div);
      } else {
        cell.prepend(div);
      }
      n += 1;
    }
  }
  function field(tr, cls) {
    return tr.querySelector('.' + CSS.escape(cls));
  }
  function label(tr) {
    var cell = tr.querySelector('td');
    var text = cell ? cell.textContent.replace(/\s+/g, ' ').trim() : '';
    return text || 'row';
  }

  // The settings of one table, flattened: [{group, action, relationship,
  // source, hidden, limit}].
  function parseSettings(table) {
    var raw;
    try {
      raw = JSON.parse(table.getAttribute('data-r-tabledrag') || '{}');
    } catch (e) {
      return [];
    }
    var out = [];
    Object.keys(raw).forEach(function (group) {
      var list = raw[group];
      Object.keys(list).forEach(function (k) {
        var s = list[k];
        out.push({
          group: group,
          target: s.target || group,
          source: s.source || s.target || group,
          action: s.action,
          relationship: s.relationship,
          hidden: s.hidden !== false,
          limit: parseInt(s.limit, 10) || 0,
        });
      });
    });
    return out;
  }

  function TableDrag(table) {
    this.table = table;
    this.settings = parseSettings(table);
    this.tree = this.settings.some(function (s) { return s.relationship === 'parent' || s.action === 'depth'; });
    this.limit = 0;
    var self = this;
    this.settings.forEach(function (s) {
      if (s.action === 'match' && s.relationship === 'parent' && s.limit) {
        self.limit = s.limit;
      }
    });
    // The value of a parent field of a root row (`0`, `''` or a menu name).
    this.rootValues = {};
    rows(table).forEach(function (tr) {
      if (!isDraggable(tr) || depthOf(tr) !== 0) {
        return;
      }
      self.settings.forEach(function (s) {
        var f = field(tr, s.group);
        if (s.relationship === 'parent' && f && !(s.group in self.rootValues)) {
          self.rootValues[s.group] = f.value;
        }
      });
    });
    this.build();
  }

  TableDrag.prototype.build = function () {
    var self = this;
    var table = this.table;
    table.classList.add('r-tabledrag');
    // The toggle and the unsaved-changes note.
    var bar = document.createElement('div');
    bar.className = 'r-tabledrag-toggle';
    var hiddenGroups = this.settings.filter(function (s) { return s.hidden; });
    if (hiddenGroups.length) {
      var toggle = document.createElement('button');
      toggle.type = 'button';
      toggle.className = 'r-button r-button--small r-tabledrag-toggle__button';
      bar.appendChild(toggle);
      this.toggle = toggle;
      toggle.addEventListener('click', function () {
        setShowWeights(!showWeights());
        self.applyColumns();
      });
    }
    var wrapper = table.closest('.r-table-wrapper') || table;
    wrapper.before(bar);
    this.bar = bar;
    rows(table).forEach(function (tr) {
      if (isDraggable(tr)) {
        self.addHandle(tr);
      }
    });
    this.applyColumns();
  };

  // Hides (or shows) the cells of the hidden groups' fields and their headers.
  TableDrag.prototype.applyColumns = function () {
    var show = showWeights();
    var table = this.table;
    var columns = {};
    this.settings.forEach(function (s) {
      if (!s.hidden) {
        return;
      }
      rows(table).forEach(function (tr) {
        var f = field(tr, s.group);
        var cell = f && f.closest('td');
        if (cell) {
          columns[cell.cellIndex] = true;
          if (f.type !== 'hidden') {
            cell.classList.toggle('r-tabledrag-hidden', !show);
          }
        }
      });
    });
    // Column index => header cell (headers may span columns).
    var headers = [];
    Array.prototype.forEach.call(table.querySelectorAll('thead tr:first-child > th, thead tr:first-child > td'), function (th) {
      var span = parseInt(th.getAttribute('colspan'), 10) || 1;
      for (var k = 0; k < span; k++) {
        headers.push(span === 1 ? th : null);
      }
    });
    Object.keys(columns).forEach(function (i) {
      var th = headers[i];
      // Only a header that labels a visible field column.
      if (th && table.querySelector('tbody td:nth-child(' + (Number(i) + 1) + ') :not([type="hidden"])')) {
        th.classList.toggle('r-tabledrag-hidden', !show);
      }
    });
    if (this.toggle) {
      this.toggle.textContent = show ? 'Hide row weights' : 'Show row weights';
      this.toggle.setAttribute('aria-pressed', show ? 'true' : 'false');
    }
    table.classList.toggle('r-tabledrag--weights', show);
  };

  TableDrag.prototype.addHandle = function (tr) {
    var self = this;
    var cell = tr.querySelector('td');
    if (!cell || cell.querySelector('.r-tabledrag-handle')) {
      return;
    }
    var handle = document.createElement('button');
    handle.type = 'button';
    handle.className = 'r-tabledrag-handle';
    handle.setAttribute('aria-label', 'Move ' + label(tr));
    handle.setAttribute('title', 'Drag to re-order; or use the arrow keys');
    var indents = cell.querySelectorAll('.js-indentation, .indentation');
    if (indents.length) {
      indents[indents.length - 1].after(handle);
    } else {
      cell.prepend(handle);
    }
    handle.addEventListener('keydown', function (e) {
      var moved = false;
      switch (e.key) {
        case 'ArrowUp': moved = self.moveBy(tr, -1); break;
        case 'ArrowDown': moved = self.moveBy(tr, 1); break;
        case 'ArrowLeft': moved = self.tree && self.indent(tr, -1); break;
        case 'ArrowRight': moved = self.tree && self.indent(tr, 1); break;
        default: return;
      }
      e.preventDefault();
      if (moved) {
        handle.focus();
        self.changed(tr);
      }
    });
    handle.addEventListener('pointerdown', function (e) {
      if (e.button !== 0) {
        return;
      }
      e.preventDefault();
      self.startDrag(tr, handle, e);
    });
  };

  // The row and the rows below it that are deeper (its children).
  TableDrag.prototype.block = function (tr) {
    var out = [tr];
    if (!this.tree) {
      return out;
    }
    var depth = depthOf(tr);
    var next = tr.nextElementSibling;
    while (next && isDraggable(next) && depthOf(next) > depth) {
      out.push(next);
      next = next.nextElementSibling;
    }
    return out;
  };

  // Moves the row (with its children) one step up or down: past the
  // previous row (and, in a tree, past the next row's whole block).
  TableDrag.prototype.moveBy = function (tr, dir) {
    var block = this.block(tr);
    var first = block[0];
    var last = block[block.length - 1];
    if (dir < 0) {
      var prev = first.previousElementSibling;
      if (!prev) {
        return false;
      }
      // In a tree, jump over the previous row's block start (its root).
      if (this.tree) {
        var depth = depthOf(first);
        while (prev.previousElementSibling && isDraggable(prev) && depthOf(prev) > depth) {
          prev = prev.previousElementSibling;
        }
      }
      block.forEach(function (r) { prev.before(r); });
    } else {
      var next = last.nextElementSibling;
      if (!next) {
        return false;
      }
      var after = next;
      if (this.tree && isDraggable(next)) {
        var nb = this.block(next);
        after = nb[nb.length - 1];
      }
      var anchor = after;
      block.forEach(function (r) {
        anchor.after(r);
        anchor = r;
      });
    }
    this.fixDepth(tr);
    return true;
  };

  // Changes the depth of a tree row (and its children) by `delta`, within
  // the depth the previous row allows and the limit.
  TableDrag.prototype.indent = function (tr, delta) {
    var depth = depthOf(tr);
    var prev = tr.previousElementSibling;
    while (prev && !isDraggable(prev)) {
      prev = prev.previousElementSibling;
    }
    var max = prev ? depthOf(prev) + 1 : 0;
    if (this.limit) {
      max = Math.min(max, this.limit - 1);
    }
    var target = Math.max(0, Math.min(max, depth + delta));
    if (target === depth) {
      return false;
    }
    var diff = target - depth;
    this.block(tr).forEach(function (r) { setDepth(r, depthOf(r) + diff); });
    return true;
  };

  // After a vertical move a tree row may be deeper than its new previous row
  // allows: lift it (and its children).
  TableDrag.prototype.fixDepth = function (tr) {
    if (!this.tree) {
      return;
    }
    var prev = tr.previousElementSibling;
    while (prev && !isDraggable(prev)) {
      prev = prev.previousElementSibling;
    }
    var max = prev ? depthOf(prev) + 1 : 0;
    var depth = depthOf(tr);
    if (depth > max) {
      var diff = max - depth;
      this.block(tr).forEach(function (r) { setDepth(r, Math.max(0, depthOf(r) + diff)); });
    }
  };

  // Moves `list` (rows in document order) before `ref` or after it.
  function moveRows(list, ref, after) {
    var anchor = ref;
    list.forEach(function (r) {
      if (after) {
        anchor.after(r);
        anchor = r;
      } else {
        ref.before(r);
      }
    });
  }
  // The rows from `a` up to (not including) `b`, both siblings, `a` first.
  function rowsBetween(a, b) {
    var out = [];
    for (var r = a; r && r !== b; r = r.nextElementSibling) {
      out.push(r);
    }
    return out;
  }

  TableDrag.prototype.startDrag = function (tr, handle, start) {
    var self = this;
    var block = this.block(tr);
    var startX = start.clientX;
    var startDepth = depthOf(tr);
    // A drag that never got its pointerup (an earlier browser bug) leaves
    // no marked rows behind.
    Array.prototype.forEach.call(this.table.querySelectorAll('.r-tabledrag-dragging'), function (r) {
      r.classList.remove('r-tabledrag-dragging');
    });
    block.forEach(function (r) { r.classList.add('r-tabledrag-dragging'); });
    try {
      handle.setPointerCapture(start.pointerId);
    } catch (err) {
      // The listeners below are on the document: the drag works without it.
    }
    var move = function (e) {
      if (e.pointerId !== start.pointerId) {
        return;
      }
      var over = document.elementFromPoint(start.clientX, e.clientY);
      var target = over && over.closest('tr');
      if (target && target.parentNode === tr.parentNode && block.indexOf(target) < 0) {
        var rect = target.getBoundingClientRect();
        var below = e.clientY > rect.top + rect.height / 2;
        var first = block[0];
        var last = block[block.length - 1];
        // The dragged rows stay in the document: the rows they pass move
        // instead. Safari releases the pointer capture of a handle whose row
        // leaves the document, and the drag then never ends.
        if (below && target.compareDocumentPosition(last) & Node.DOCUMENT_POSITION_PRECEDING) {
          var anchor = target;
          if (self.tree && isDraggable(target)) {
            var tb = self.block(target);
            anchor = tb[tb.length - 1];
          }
          moveRows(rowsBetween(last.nextElementSibling, anchor.nextElementSibling), first, false);
        } else if (!below && target.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING) {
          moveRows(rowsBetween(target, first), last, true);
        }
        self.fixDepth(tr);
      }
      if (self.tree) {
        var wanted = startDepth + Math.round((e.clientX - startX) / INDENT);
        var current = depthOf(tr);
        if (wanted !== current) {
          self.indent(tr, wanted - current);
        }
      }
    };
    var end = function (e) {
      if (e && e.pointerId !== undefined && e.pointerId !== start.pointerId) {
        return;
      }
      document.removeEventListener('pointermove', move);
      document.removeEventListener('pointerup', end);
      document.removeEventListener('pointercancel', end);
      window.removeEventListener('blur', end);
      block.forEach(function (r) { r.classList.remove('r-tabledrag-dragging'); });
      self.changed(tr);
      handle.focus();
    };
    document.addEventListener('pointermove', move);
    document.addEventListener('pointerup', end);
    document.addEventListener('pointercancel', end);
    window.addEventListener('blur', end);
  };

  // The previous row with a smaller depth.
  function parentRow(tr) {
    var depth = depthOf(tr);
    var prev = tr.previousElementSibling;
    while (prev) {
      if (isDraggable(prev) && depthOf(prev) < depth) {
        return prev;
      }
      prev = prev.previousElementSibling;
    }
    return null;
  }

  // The rows of the section of `tr` (between non-draggable rows).
  function section(tr) {
    var out = [];
    var r = tr;
    while (r.previousElementSibling && isDraggable(r.previousElementSibling)) {
      r = r.previousElementSibling;
    }
    while (r && isDraggable(r)) {
      out.push(r);
      r = r.nextElementSibling;
    }
    return out;
  }
  // The title row above the section of `tr` (`region-title-<region>`).
  function sectionRegion(tr) {
    var r = tr.previousElementSibling;
    while (r) {
      var m = /(?:^|\s)region-title-(\S+)/.exec(r.className);
      if (m) {
        return m[1];
      }
      r = r.previousElementSibling;
    }
    return null;
  }

  function setValue(f, value) {
    if (f.value === String(value)) {
      return;
    }
    if (f.tagName === 'SELECT' && !Array.prototype.some.call(f.options, function (o) { return o.value === String(value); })) {
      return;
    }
    f.value = value;
    f.dispatchEvent(new Event('change', { bubbles: true }));
  }

  TableDrag.prototype.updateFields = function (tr) {
    var self = this;
    this.settings.forEach(function (s) {
      var f = field(tr, s.group);
      if (!f) {
        return;
      }
      if (s.action === 'depth') {
        self.block(tr).forEach(function (r) {
          var df = field(r, s.group);
          if (df) {
            setValue(df, depthOf(r));
          }
        });
      } else if (s.action === 'match' && s.relationship === 'parent') {
        self.block(tr).forEach(function (r) {
          var pf = field(r, s.group);
          var parent = parentRow(r);
          if (!pf) {
            return;
          }
          if (parent) {
            var src = field(parent, s.source);
            if (src) {
              setValue(pf, src.value);
            }
          } else if (s.group in self.rootValues) {
            setValue(pf, self.rootValues[s.group]);
          }
        });
      } else if (s.action === 'match') {
        var neighbours = section(tr).filter(function (r) { return r !== tr; });
        var other = neighbours.length ? field(neighbours[0], s.group) : null;
        if (other) {
          setValue(f, other.value);
        } else {
          var region = sectionRegion(tr);
          if (region) {
            setValue(f, region);
          }
        }
      }
    });
    // `order`: after the match fields, so the sibling groups are final.
    this.settings.forEach(function (s) {
      if (s.action !== 'order') {
        return;
      }
      var siblings;
      if (self.tree) {
        var parent = parentRow(tr);
        var depth = depthOf(tr);
        siblings = rows(self.table).filter(function (r) {
          return isDraggable(r) && depthOf(r) === depth && parentRow(r) === parent;
        });
      } else {
        siblings = section(tr);
      }
      var fields = siblings.map(function (r) { return field(r, s.group); }).filter(Boolean);
      if (!fields.length) {
        return;
      }
      var values = fields.map(function (f) { return parseInt(f.value, 10) || 0; }).sort(function (a, b) { return a - b; });
      var distinct = values.every(function (v, i) { return i === 0 || v !== values[i - 1]; });
      if (!distinct) {
        var min = values[0];
        if (fields[0].tagName === 'SELECT') {
          min = Math.min.apply(null, Array.prototype.map.call(fields[0].options, function (o) { return parseInt(o.value, 10) || 0; }));
          // Centre the run of weights in the select's range when it fits.
          min = Math.max(min, values[0]);
        }
        values = fields.map(function (f, i) { return min + i; });
      }
      fields.forEach(function (f, i) { setValue(f, values[i]); });
    });
  };

  // Region sections (block layout): a section's "No blocks in this region"
  // row (`region-message`) shows only while the section has no row.
  TableDrag.prototype.updateRegionMessages = function () {
    rows(this.table).forEach(function (tr) {
      if (!tr.classList.contains('region-message')) {
        return;
      }
      var next = tr.nextElementSibling;
      var populated = false;
      while (next && !next.classList.contains('region-title')) {
        if (isDraggable(next)) {
          populated = true;
        }
        next = next.nextElementSibling;
      }
      var prev = tr.previousElementSibling;
      while (!populated && prev && !prev.classList.contains('region-title')) {
        if (isDraggable(prev)) {
          populated = true;
        }
        prev = prev.previousElementSibling;
      }
      tr.classList.toggle('region-populated', populated);
      tr.classList.toggle('region-empty', !populated);
    });
  };

  TableDrag.prototype.changed = function (tr) {
    this.updateFields(tr);
    this.updateRegionMessages();
    tr.classList.add('r-tabledrag-changed');
    var marker = tr.querySelector('.r-tabledrag-changed-marker');
    if (!marker) {
      marker = document.createElement('abbr');
      marker.className = 'r-tabledrag-changed-marker';
      marker.title = 'Changed';
      marker.textContent = '*';
      var handle = tr.querySelector('.r-tabledrag-handle');
      if (handle) {
        handle.after(marker);
      }
    }
    if (!this.warning) {
      this.warning = document.createElement('div');
      this.warning.className = 'r-tabledrag-warning r-message r-message--warning';
      this.warning.setAttribute('role', 'status');
      this.warning.textContent = '* You have unsaved changes.';
      this.bar.appendChild(this.warning);
    }
    var row = rows(this.table).filter(isDraggable).indexOf(tr) + 1;
    var depth = this.tree ? ', level ' + (depthOf(tr) + 1) : '';
    Rupal.announce(label(tr) + ': row ' + row + depth);
  };

  Rupal.TableDrag = TableDrag;
  Rupal.modules.push(function tabledrag(root) {
    Rupal.once('tabledrag', Rupal.find(root, 'table[data-r-tabledrag]'), function (table) {
      // eslint-disable-next-line no-new
      new TableDrag(table);
    });
  });
})();
