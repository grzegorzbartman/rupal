// Rupal Base: autocomplete for text fields with
// `data-autocomplete-path` (entity_autocomplete and routed autocomplete
// paths). The path answers `?q=<text>` with JSON `[{value, label}]`. The
// field becomes an ARIA combobox with a list box; Up/Down choose, Enter or
// a click takes the value, Escape closes. For comma-separated fields (tags)
// the text after the last comma is searched and replaced. Without JS the
// field takes the typed text ("Name (id)" or a new name), as in Drupal.
(function () {
  'use strict';

  var Rupal = window.Rupal = window.Rupal || { modules: [] };
  var counter = 0;

  function lastTerm(value) {
    var parts = value.split(',');
    return parts[parts.length - 1].trim();
  }
  function replaceLast(value, replacement, tags) {
    if (!tags) {
      return replacement;
    }
    var parts = value.split(',');
    parts[parts.length - 1] = (parts.length > 1 ? ' ' : '') + replacement;
    return parts.join(',');
  }

  Rupal.modules.push(function autocomplete(root) {
    Rupal.once('autocomplete', Rupal.find(root, 'input[data-autocomplete-path]'), function (input) {
      counter += 1;
      var listId = (input.id || 'r-autocomplete-' + counter) + '--listbox';
      var tags = input.classList.contains('r-autocomplete--tags') || /tags/.test(input.getAttribute('data-autocomplete-path') || '') && input.value.indexOf(',') >= 0;
      var list = document.createElement('ul');
      list.id = listId;
      list.className = 'r-autocomplete__list';
      list.setAttribute('role', 'listbox');
      list.hidden = true;
      var wrap = document.createElement('div');
      wrap.className = 'r-autocomplete';
      input.parentNode.insertBefore(wrap, input);
      wrap.appendChild(input);
      wrap.appendChild(list);
      input.setAttribute('role', 'combobox');
      input.setAttribute('aria-autocomplete', 'list');
      input.setAttribute('aria-expanded', 'false');
      input.setAttribute('aria-controls', listId);
      input.setAttribute('autocomplete', 'off');
      var items = [];
      var active = -1;
      var timer = null;
      var request = 0;

      function close() {
        list.hidden = true;
        list.textContent = '';
        items = [];
        active = -1;
        input.setAttribute('aria-expanded', 'false');
        input.removeAttribute('aria-activedescendant');
      }
      function highlight(i) {
        items.forEach(function (li, j) {
          li.setAttribute('aria-selected', j === i ? 'true' : 'false');
          li.classList.toggle('is-active', j === i);
        });
        active = i;
        if (i >= 0) {
          input.setAttribute('aria-activedescendant', items[i].id);
          items[i].scrollIntoView({ block: 'nearest' });
        } else {
          input.removeAttribute('aria-activedescendant');
        }
      }
      function choose(i) {
        var item = items[i];
        if (!item) {
          return;
        }
        input.value = replaceLast(input.value, item.getAttribute('data-value'), tags || input.value.indexOf(',') >= 0);
        close();
        input.dispatchEvent(new Event('change', { bubbles: true }));
        input.focus();
      }
      function show(data) {
        close();
        if (!Array.isArray(data) || !data.length) {
          return;
        }
        data.forEach(function (d, i) {
          var li = document.createElement('li');
          li.id = listId + '-' + i;
          li.setAttribute('role', 'option');
          li.setAttribute('aria-selected', 'false');
          li.setAttribute('data-value', d.value);
          // Labels are HTML from the server (escaped entity labels).
          li.innerHTML = d.label;
          li.addEventListener('mousedown', function (e) {
            e.preventDefault();
            choose(i);
          });
          list.appendChild(li);
          items.push(li);
        });
        list.hidden = false;
        input.setAttribute('aria-expanded', 'true');
        Rupal.announce(items.length + (items.length === 1 ? ' result is available.' : ' results are available.'));
      }
      function search() {
        var term = lastTerm(input.value);
        if (term === '') {
          close();
          return;
        }
        var path = input.getAttribute('data-autocomplete-path');
        var url = path + (path.indexOf('?') >= 0 ? '&' : '?') + 'q=' + encodeURIComponent(term);
        var mine = ++request;
        input.classList.add('is-loading');
        fetch(url, { headers: { Accept: 'application/json' }, credentials: 'same-origin' })
          .then(function (r) { return r.ok ? r.json() : []; })
          .then(function (data) {
            if (mine === request) {
              show(data);
            }
          })
          .catch(close)
          .finally(function () { input.classList.remove('is-loading'); });
      }
      input.addEventListener('input', function () {
        window.clearTimeout(timer);
        timer = window.setTimeout(search, 250);
      });
      input.addEventListener('keydown', function (e) {
        if (list.hidden) {
          if (e.key === 'ArrowDown' && input.value !== '') {
            search();
            e.preventDefault();
          }
          return;
        }
        switch (e.key) {
          case 'ArrowDown':
            highlight(Math.min(items.length - 1, active + 1));
            e.preventDefault();
            break;
          case 'ArrowUp':
            highlight(Math.max(-1, active - 1));
            e.preventDefault();
            break;
          case 'Enter':
            if (active >= 0) {
              choose(active);
              e.preventDefault();
            }
            break;
          case 'Escape':
            close();
            e.preventDefault();
            break;
          case 'Tab':
            close();
            break;
          default:
            break;
        }
      });
      input.addEventListener('blur', function () {
        window.setTimeout(close, 150);
      });
    });
  });
})();
