// Rupal Base: the module loader of Rupal's plain JS. No jQuery, no Drupal behaviors, no drupalSettings: each module reads
// the markup of Rupal's templates (classes, `data-r-*` attributes) and runs
// on the page and again on content that htmx swaps in (`htmx:load`).
//
//   Rupal.modules.push(function (root) { ... });   // in a module file
//   Rupal.attach(element);                          // after own DOM changes
//   Rupal.t('Text @x', {'@x': y})                   // placeholders only
//
// Every module is progressive enhancement: the markup works without JS.
(function () {
  'use strict';

  var Rupal = window.Rupal = window.Rupal || { modules: [] };
  if (!Rupal.modules) {
    Rupal.modules = [];
  }

  // Strings come translated from the server (data attributes); `t` only
  // fills placeholders.
  Rupal.t = function (text, args) {
    if (!args) {
      return text;
    }
    return text.replace(/[@%:][a-zA-Z_]+/g, function (key) {
      return Object.prototype.hasOwnProperty.call(args, key) ? String(args[key]) : key;
    });
  };

  // Runs `fn` once per element: marks it with `data-r-once-<name>`.
  Rupal.once = function (name, elements, fn) {
    Array.prototype.forEach.call(elements, function (el) {
      var key = 'rOnce' + name.replace(/(^|-)([a-z])/g, function (m, d, c) { return c.toUpperCase(); });
      if (el.dataset[key]) {
        return;
      }
      el.dataset[key] = '1';
      fn(el);
    });
  };

  // Elements of `root` (and `root` itself) that match `selector`.
  Rupal.find = function (root, selector) {
    var out = [];
    if (root.nodeType === 1 && root.matches(selector)) {
      out.push(root);
    }
    if (root.querySelectorAll) {
      Array.prototype.push.apply(out, root.querySelectorAll(selector));
    }
    return out;
  };

  // A polite announcement for screen readers.
  Rupal.announce = function (text, priority) {
    var id = 'r-announce-' + (priority === 'assertive' ? 'assertive' : 'polite');
    var region = document.getElementById(id);
    if (!region) {
      region = document.createElement('div');
      region.id = id;
      region.className = 'r-visually-hidden';
      region.setAttribute('aria-live', priority === 'assertive' ? 'assertive' : 'polite');
      document.body.appendChild(region);
    }
    region.textContent = '';
    window.setTimeout(function () { region.textContent = text; }, 50);
  };

  Rupal.attach = function (root) {
    Rupal.modules.forEach(function (fn) {
      try {
        fn(root || document);
      } catch (e) {
        if (window.console) {
          window.console.error(e);
        }
      }
    });
  };

  // Tables with a "select all" checkbox (bulk forms, `th.select-all`): the header checkbox
  // checks the row checkboxes; rows of checked boxes get `selected`.
  Rupal.modules.push(function selectAll(root) {
    Rupal.once('select-all', Rupal.find(root, 'table'), function (table) {
      var rows = table.querySelectorAll('tbody input[type="checkbox"]');
      if (!rows.length || table.querySelector('[data-r-select-all]') || table.hasAttribute('data-r-tabledrag')) {
        return;
      }
      // The form API marks the header cell of a `tableselect` table.
      var th = table.querySelector('thead th.select-all');
      if (!th || th.textContent.trim() !== '' || th.querySelector('input')) {
        return;
      }
      var all = document.createElement('input');
      all.type = 'checkbox';
      all.setAttribute('data-r-select-all', '');
      all.setAttribute('aria-label', th.getAttribute('data-r-select-all-label') || 'Select all rows in this table');
      th.appendChild(all);
      var sync = function () {
        rows.forEach(function (box) {
          var tr = box.closest('tr');
          if (tr) {
            tr.classList.toggle('selected', box.checked);
          }
        });
        all.checked = Array.prototype.every.call(rows, function (b) { return b.checked; });
      };
      all.addEventListener('change', function () {
        rows.forEach(function (box) { box.checked = all.checked; });
        sync();
      });
      rows.forEach(function (box) { box.addEventListener('change', sync); });
      sync();
    });
  });

  // Disclosure menus (dropbuttons) close on Escape and on a click outside.
  Rupal.modules.push(function dropbuttons(root) {
    Rupal.once('dropbutton', Rupal.find(root, '.r-dropbutton__more'), function (details) {
      details.addEventListener('keydown', function (e) {
        if (e.key === 'Escape' && details.open) {
          details.open = false;
          details.querySelector('summary').focus();
        }
      });
    });
  });
  document.addEventListener('click', function (e) {
    document.querySelectorAll('.r-dropbutton__more[open]').forEach(function (details) {
      if (!details.contains(e.target)) {
        details.open = false;
      }
    });
  });

  // Details that hold an error open themselves (Drupal opens them on the
  // server too; this covers content swapped in by AJAX).
  Rupal.modules.push(function detailsWithErrors(root) {
    Rupal.find(root, 'details').forEach(function (d) {
      if (!d.open && d.querySelector('.r-form-item--error, [aria-invalid="true"]')) {
        d.open = true;
      }
    });
  });

  // A table wrapper that scrolls sideways (a narrow screen) takes the
  // keyboard focus, so the arrow keys scroll it (WCAG 2.1.1; axe
  // `scrollable-region-focusable`). Wrappers that fit get no tab stop.
  var scrollWrappers = [];
  var syncScrollWrapper = function (el) {
    if (el.scrollWidth > el.clientWidth + 1) {
      if (!el.hasAttribute('tabindex')) {
        el.setAttribute('tabindex', '0');
        el.setAttribute('data-r-scroll-focus', '');
      }
    } else if (el.hasAttribute('data-r-scroll-focus')) {
      el.removeAttribute('tabindex');
      el.removeAttribute('data-r-scroll-focus');
    }
  };
  Rupal.modules.push(function scrollableTables(root) {
    Rupal.once('scroll-focus', Rupal.find(root, '.r-table-wrapper'), function (el) {
      scrollWrappers.push(el);
      syncScrollWrapper(el);
    });
  });
  window.addEventListener('resize', function () {
    scrollWrappers.forEach(syncScrollWrapper);
  });

  document.documentElement.classList.add('r-js');
  document.addEventListener('DOMContentLoaded', function () { Rupal.attach(document); });
  document.addEventListener('htmx:load', function (e) {
    if (e.target !== document.body) {
      Rupal.attach(e.target);
    }
  });
})();
