// Rupal Base: the text filter of list tables (the module list, the uninstall
// list, the views list): a search field with `data-table="<selector>"` and
// the class `table-filter-text` or `views-filter-text` (or `block-filter-text`
// with `data-element`, the block library) hides the rows (`tbody tr`) of the
// matched element(s) whose `.table-filter-text-source` (`.block-filter-text-source`)
// text does not contain the typed text. Package groups (`<details>` around a
// table) without a visible row are hidden, the others open while filtering.
// Without JS the field is hidden (`js-show`) and every row shows.
(function () {
  'use strict';
  var Rupal = window.Rupal = window.Rupal || { modules: [] };

  function text(row) {
    var sources = row.querySelectorAll('.table-filter-text-source, .block-filter-text-source');
    var parts = [];
    if (!sources.length) {
      return row.textContent.toLowerCase();
    }
    Array.prototype.forEach.call(sources, function (s) { parts.push(s.textContent); });
    return parts.join(' ').toLowerCase();
  }

  function apply(input) {
    var query = input.value.trim().toLowerCase();
    var active = query.length >= 2;
    var shown = 0;
    document.querySelectorAll(input.getAttribute('data-table') || input.getAttribute('data-element')).forEach(function (scope) {
      scope.querySelectorAll('tbody tr:not(.r-table__empty)').forEach(function (row) {
        var match = !active || text(row).indexOf(query) !== -1;
        row.hidden = !match;
        if (match) {
          shown += 1;
        }
      });
      scope.querySelectorAll('details').forEach(function (group) {
        if (!group.querySelector('tbody tr')) {
          return;
        }
        var visible = group.querySelector('tbody tr:not([hidden])');
        group.hidden = active && !visible;
        if (active && visible) {
          group.open = true;
        }
      });
    });
    if (active) {
      Rupal.announce(Rupal.t(input.getAttribute('data-r-filter-count') || '@count items found', { '@count': shown }));
    }
  }

  Rupal.modules.push(function tableFilter(root) {
    Rupal.once('table-filter', Rupal.find(root, 'input.table-filter-text[data-table], input.views-filter-text[data-table], input.block-filter-text[data-element]'), function (input) {
      var timer = null;
      input.addEventListener('input', function () {
        window.clearTimeout(timer);
        timer = window.setTimeout(function () { apply(input); }, 120);
      });
      // Enter in the filter must not submit the form around it.
      input.addEventListener('keydown', function (e) {
        if (e.key === 'Enter') {
          e.preventDefault();
          apply(input);
        }
      });
      if (input.value) {
        apply(input);
      }
    });
  });
})();
