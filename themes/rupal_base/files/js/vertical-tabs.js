// Rupal Base: vertical tabs. The `vertical_tabs` element holds
// `<details>` groups; without JS they stack. With JS the summaries become
// a vertical tab list (ARIA tabs: arrow keys move, Home/End jump) and one
// group shows at a time. The hidden `<name>__active_tab` input keeps the
// open group across a rebuild; a group with an error opens first.
(function () {
  'use strict';

  var Rupal = window.Rupal = window.Rupal || { modules: [] };
  var counter = 0;

  Rupal.modules.push(function verticalTabs(root) {
    Rupal.once('vertical-tabs', Rupal.find(root, '.r-vertical-tabs'), function (wrapper) {
      var panes = Array.prototype.filter.call(wrapper.querySelectorAll('details'), function (d) {
        return d.parentElement.closest('details') === null || !wrapper.contains(d.parentElement.closest('details'));
      });
      if (panes.length < 2) {
        return;
      }
      counter += 1;
      var activeInput = wrapper.querySelector('input[type="hidden"][name$="__active_tab"]');
      var list = document.createElement('div');
      list.className = 'r-vertical-tabs__list';
      list.setAttribute('role', 'tablist');
      list.setAttribute('aria-orientation', 'vertical');
      var tabs = [];
      panes.forEach(function (pane, i) {
        if (!pane.id) {
          pane.id = 'r-vertical-tabs-' + counter + '-' + i;
        }
        var summary = pane.querySelector('summary');
        var tab = document.createElement('button');
        tab.type = 'button';
        tab.className = 'r-vertical-tabs__tab';
        tab.id = pane.id + '--tab';
        tab.setAttribute('role', 'tab');
        tab.setAttribute('aria-controls', pane.id);
        var title = document.createElement('strong');
        title.textContent = summary ? summary.textContent.trim() : String(i + 1);
        tab.appendChild(title);
        var description = pane.querySelector('.r-details__summary-description, .summary');
        if (description) {
          var small = document.createElement('small');
          small.textContent = description.textContent.trim();
          tab.appendChild(small);
        }
        list.appendChild(tab);
        tabs.push(tab);
        pane.classList.add('r-vertical-tabs__pane');
        pane.setAttribute('role', 'tabpanel');
        pane.setAttribute('aria-labelledby', tab.id);
        tab.addEventListener('click', function () { select(i, true); });
        tab.addEventListener('keydown', function (e) {
          var next = null;
          if (e.key === 'ArrowDown' || e.key === 'ArrowRight') next = (i + 1) % tabs.length;
          if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') next = (i - 1 + tabs.length) % tabs.length;
          if (e.key === 'Home') next = 0;
          if (e.key === 'End') next = tabs.length - 1;
          if (next !== null) {
            e.preventDefault();
            select(next, true);
          }
        });
      });
      function select(index, focus) {
        panes.forEach(function (pane, j) {
          var on = j === index;
          pane.open = on;
          pane.hidden = !on;
          tabs[j].setAttribute('aria-selected', on ? 'true' : 'false');
          tabs[j].tabIndex = on ? 0 : -1;
        });
        if (activeInput) {
          activeInput.value = panes[index].id;
        }
        if (focus) {
          tabs[index].focus();
        }
      }
      wrapper.classList.add('r-vertical-tabs--js');
      wrapper.insertBefore(list, wrapper.firstChild);
      var start = 0;
      panes.forEach(function (pane, j) {
        if (activeInput && activeInput.value === pane.id) {
          start = j;
        }
      });
      panes.forEach(function (pane, j) {
        if (pane.querySelector('[aria-invalid="true"], .r-form-item--error')) {
          start = j;
        }
      });
      select(start, false);
    });
  });
})();
