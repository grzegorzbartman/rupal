// Rupal Admin: the Views UI client. The edit page's links open
// their forms in a `<dialog>` (rupal_base `ajax.js`: `use-ajax` links,
// `/nojs/` becomes `/ajax/`). The server's `viewsSetForm` command names the
// URL the dialog's form posts to: each submit button of that form posts
// there through htmx (the server answers with the next form, or closes the
// dialog and replaces the display tab). Without JS every link opens the
// form as a page.
(function () {
  'use strict';

  var Rupal = window.Rupal = window.Rupal || { modules: [] };

  function ajaxUrl(url) {
    var u = new URL(url.replace(/\/nojs(\/|$|\?|#)/, '/ajax$1'), window.location.href);
    u.searchParams.set('_wrapper_format', 'drupal_ajax');
    return u.pathname + u.search;
  }

  function bindForm(form, url) {
    var target = ajaxUrl(url);
    form.querySelectorAll('input[type="submit"], button[type="submit"]').forEach(function (button) {
      var vals = { _drupal_ajax: '1' };
      if (button.name) {
        vals._triggering_element_name = button.name;
        vals._triggering_element_value = button.value;
      }
      button.setAttribute('hx-post', target);
      button.setAttribute('hx-swap', 'none');
      button.setAttribute('hx-vals', JSON.stringify(vals));
      button.setAttribute('data-r-ajax-progress', 'throbber');
    });
    if (!form.dataset.rViewsBound) {
      form.dataset.rViewsBound = '1';
      // Enter in a text field: the form's first submit button, by AJAX.
      form.addEventListener('submit', function (e) {
        e.preventDefault();
        var first = form.querySelector('[hx-post]');
        if (first) {
          window.htmx.trigger(first, 'click');
        }
      });
    }
    if (window.htmx) {
      window.htmx.process(form);
    }
  }

  // "Update preview" through htmx (its #ajax replaces
  // #views-preview-wrapper) when Auto preview is checked.
  function triggerPreview(force) {
    var live = document.getElementById('edit-displays-live-preview');
    var button = document.getElementById('preview-submit');
    if (button && window.htmx && (force || (live && live.checked))) {
      window.htmx.trigger(button, 'click');
    }
  }

  // The first preview of the edit page, and a click on Auto preview.
  Rupal.modules.push(function viewsLivePreview(root) {
    Rupal.once('views-live-preview', Rupal.find(root, '#edit-displays-live-preview'), function (live) {
      live.addEventListener('change', function () {
        if (live.checked) {
          triggerPreview(true);
        }
      });
      if (live.checked && !document.getElementById('views-live-preview')) {
        triggerPreview(true);
      }
    });
  });

  document.addEventListener('rupal:command', function (e) {
    var d = e.detail || {};
    var data = d.data || {};
    switch (d.command) {
      case 'viewsSetForm': {
        var dialogs = document.querySelectorAll('dialog.r-dialog');
        var dialog = dialogs[dialogs.length - 1];
        var form = dialog && dialog.querySelector('form');
        if (form && data.url) {
          bindForm(form, data.url);
        }
        break;
      }
      case 'viewsHighlight':
        document.querySelectorAll('.r-views-highlight').forEach(function (el) { el.classList.remove('r-views-highlight'); });
        if (data.selector) {
          document.querySelectorAll(data.selector).forEach(function (el) { el.classList.add('r-views-highlight'); });
        }
        break;
      case 'viewsShowButtons':
        // The view has unsaved changes: show the note and the buttons.
        if (data.changed) {
          document.querySelectorAll('.views-edit-view .view-changed, .views-edit-view .form-actions.js-hide, [data-drupal-selector="edit-actions"] .js-hide').forEach(function (el) {
            el.classList.remove('js-hide');
          });
        }
        break;
      case 'viewsTriggerPreview':
        // A dialog changed the view: the preview again when Auto preview
        // is on.
        triggerPreview();
        break;
      case 'viewsScrollTop':
        window.scrollTo(0, 0);
        break;
      case 'viewsReplaceTitle':
        if (data.title) {
          document.title = data.siteName ? data.title + ' | ' + data.siteName : data.title;
          var h1 = document.querySelector('h1');
          if (h1) {
            h1.textContent = data.title;
          }
        }
        break;
      default:
        break;
    }
  });

  // The "Add fields" (filters, sorts ...) form: the search box and the
  // category select filter the rows of the handler table. Without JS the
  // whole list shows.
  Rupal.modules.push(function handlerSearch(root) {
    Rupal.once('views-handler-search', Rupal.find(root, 'input[name="override[controls_options_search]"]'), function (search) {
      var form = search.form;
      var group = form && form.querySelector('select[name="override[controls_group]"]');
      var rows = form ? Array.prototype.slice.call(form.querySelectorAll('table tbody tr')) : [];
      if (!rows.length) {
        return;
      }
      var status = document.createElement('p');
      status.className = 'r-visually-hidden';
      status.setAttribute('aria-live', 'polite');
      search.insertAdjacentElement('afterend', status);
      var filter = function () {
        var text = search.value.trim().toLowerCase();
        var category = group ? group.value : 'all';
        var shown = 0;
        rows.forEach(function (tr) {
          var cells = tr.querySelectorAll('td');
          var title = cells[1] ? cells[1].textContent.toLowerCase() : '';
          var desc = cells[3] ? cells[3].textContent.toLowerCase() : '';
          var cat = cells[2] ? cells[2].textContent.trim() : '';
          var catOk = !category || category === 'all' || cat.toLowerCase() === (group.options[group.selectedIndex].text || '').toLowerCase();
          var textOk = text === '' || title.indexOf(text) >= 0 || desc.indexOf(text) >= 0;
          var checked = tr.querySelector('input:checked');
          tr.hidden = !(checked || (catOk && textOk));
          if (!tr.hidden) {
            shown += 1;
          }
        });
        status.textContent = shown + ' items shown';
      };
      search.addEventListener('input', filter);
      if (group) {
        group.addEventListener('change', filter);
      }
      // Enter in the search box does not submit the dialog form.
      search.addEventListener('keydown', function (e) {
        if (e.key === 'Enter') {
          e.preventDefault();
        }
      });
    });
  });

  // The display actions ("View Page", Duplicate, Delete, Disable ...) of
  // the edit page come as Drupal's `<ul class="dropbutton">`: the first
  // item stays the main action, the others go into the disclosure list of
  // a Rupal dropbutton. The "Add <display>" buttons of the display bar go
  // into an "Add" menu. Without JS all of them show as buttons.
  function moreText() {
    var hidden = document.querySelector('.r-dropbutton__more > summary .r-visually-hidden');
    return hidden ? hidden.textContent : 'List additional actions';
  }

  Rupal.modules.unshift(function viewsDropbuttons(root) {
    Rupal.once('views-dropbutton', Rupal.find(root, '.views-ui-display-tab-actions > ul.dropbutton'), function (ul) {
      var items = Array.prototype.slice.call(ul.children);
      if (!items.length) {
        return;
      }
      var wrapper = document.createElement('div');
      wrapper.className = 'r-dropbutton r-views-actions' + (items.length > 1 ? ' r-dropbutton--multiple' : '');
      var main = document.createElement('span');
      main.className = 'r-dropbutton__main';
      while (items[0].firstChild) {
        main.appendChild(items[0].firstChild);
      }
      wrapper.appendChild(main);
      if (items.length > 1) {
        var details = document.createElement('details');
        details.className = 'r-dropbutton__more';
        var summary = document.createElement('summary');
        var label = document.createElement('span');
        label.className = 'r-visually-hidden';
        label.textContent = moreText();
        summary.appendChild(label);
        details.appendChild(summary);
        var list = document.createElement('ul');
        items.slice(1).forEach(function (li) { list.appendChild(li); });
        details.appendChild(list);
        wrapper.appendChild(details);
      }
      ul.replaceWith(wrapper);
    });
    Rupal.once('views-add-display', Rupal.find(root, '.views-display-top'), function (top) {
      var buttons = Array.prototype.slice.call(top.querySelectorAll(':scope > input.add-display'));
      if (!buttons.length) {
        return;
      }
      var first = buttons[0];
      var label = first.getAttribute('data-drupal-dropdown-label') || '';
      var text = label ? first.value.replace(label, '').trim() : '';
      var menu = document.createElement('details');
      menu.className = 'r-views-add';
      var summary = document.createElement('summary');
      summary.className = 'button button--small';
      summary.textContent = text || first.value;
      menu.appendChild(summary);
      var list = document.createElement('ul');
      buttons.forEach(function (b) {
        var li = document.createElement('li');
        li.appendChild(b);
        list.appendChild(li);
      });
      menu.appendChild(list);
      var tabs = top.querySelector('#views-display-menu-tabs');
      if (tabs) {
        tabs.insertAdjacentElement('afterend', menu);
      } else {
        top.appendChild(menu);
      }
      document.addEventListener('click', function (e) {
        if (menu.open && !menu.contains(e.target)) {
          menu.open = false;
        }
      });
      menu.addEventListener('keydown', function (e) {
        if (e.key === 'Escape' && menu.open) {
          menu.open = false;
          summary.focus();
        }
      });
    });
  });

  // The links of the edit page that open a form ("Add", a setting, a
  // handler): Drupal's markup gives them `views-ajax-link`.
  // First, so that the `use-ajax` module of rupal_base binds them.
  Rupal.modules.unshift(function viewsLinks(root) {
    Rupal.find(root, 'a.views-ajax-link:not(.use-ajax)').forEach(function (a) {
      a.classList.add('use-ajax');
    });
  });
})();
