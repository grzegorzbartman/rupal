// Rupal Base: AJAX on htmx, dialogs and file uploads.
//
// - Form elements with `#ajax` carry htmx attributes from the server
//   (`hx-post`, `hx-target`, `hx-swap`, `hx-vals`); the server answers with
//   HTML: the main content for the target, and `<template hx-swap-oob>`
//   elements for the other effects. This file is the htmx extension `rupal`
//   (on `<body hx-ext="rupal">`) with the swap styles `r-*` of those
//   templates.
// - Links and buttons with the class `use-ajax` (Drupal's markup for "open
//   in a dialog") send the same request through `htmx.ajax()`; without JS
//   they are plain links to the full page.
// - Dialogs are `<dialog>` elements; off-canvas dialogs slide in on the
//   side.
// - A managed file input uploads when a file is chosen (its Upload button
//   is the no-JS fallback) and shows the upload progress.
(function () {
  'use strict';

  var Rupal = window.Rupal = window.Rupal || { modules: [] };
  if (!window.htmx) {
    return;
  }
  var htmx = window.htmx;
  // No JavaScript from attributes: `hx-on*`, `js:` values of `hx-vals`,
  // `hx-vars` and `hx-headers`, and trigger filters (`click[...]`) need
  // eval. Rupal's markup uses none of them (security follow-up S-16).
  // htmx merges a `<meta name="htmx-config">` found anywhere in the
  // document when it starts (after this deferred script): Rupal prints
  // none, so one in the page came from content and is removed.
  htmx.config.allowEval = false;
  Array.prototype.forEach.call(
    document.querySelectorAll('meta[name="htmx-config"]'),
    function (meta) { meta.parentNode.removeChild(meta); }
  );
  htmx.config.defaultSettleDelay = 0;
  htmx.config.scrollIntoViewOnBoost = false;

  function nodesOf(fragment) {
    var source = fragment.content || fragment;
    return Array.prototype.slice.call(source.childNodes);
  }
  function elementsOf(nodes) {
    return nodes.filter(function (n) { return n.nodeType === 1; });
  }
  function textOf(fragment) {
    var source = fragment.content || fragment;
    return source.textContent;
  }
  function attr(fragment, name) {
    return fragment.getAttribute ? fragment.getAttribute(name) : null;
  }

  // Dialogs.
  function openDialog(dialog) {
    var kind = dialog.getAttribute('data-r-dialog');
    if (!dialog.open) {
      if (kind === 'modal' && dialog.showModal) {
        dialog.showModal();
      } else {
        dialog.show();
      }
    }
    if (kind === 'off-canvas') {
      document.body.classList.add('r-has-off-canvas');
    }
    var focus = dialog.querySelector('.r-dialog__content [autofocus], .r-dialog__content input:not([type="hidden"]), .r-dialog__content select, .r-dialog__content textarea, .r-dialog__content button, .r-dialog__content a[href]');
    (focus || dialog.querySelector('[data-r-dialog-close]')).focus();
  }
  function closeDialog(dialog, persist) {
    if (persist) {
      dialog.setAttribute('data-r-dialog-persist', '');
    }
    if (dialog.open) {
      dialog.close();
    }
    if (dialog.getAttribute('data-r-dialog') === 'off-canvas') {
      document.body.classList.remove('r-has-off-canvas');
    }
    if (!persist && dialog.parentNode) {
      dialog.parentNode.removeChild(dialog);
    }
  }
  Rupal.dialog = { open: openDialog, close: closeDialog };
  document.addEventListener('click', function (e) {
    var close = e.target.closest && e.target.closest('[data-r-dialog-close]');
    if (close) {
      var dialog = close.closest('dialog');
      if (dialog) {
        closeDialog(dialog, false);
      }
    }
  });
  document.addEventListener('close', function (e) {
    // Escape closes a modal dialog: remove it like the close button.
    var dialog = e.target;
    if (dialog.tagName === 'DIALOG' && dialog.hasAttribute('data-r-dialog') && !dialog.hasAttribute('data-r-dialog-persist') && dialog.parentNode) {
      dialog.parentNode.removeChild(dialog);
      document.body.classList.remove('r-has-off-canvas');
    }
  }, true);

  // The jQuery methods of Drupal's `invoke` command that Rupal supports.
  function invoke(target, method, args) {
    switch (method) {
      case 'addClass': target.classList.add.apply(target.classList, String(args[0] || '').split(/\s+/).filter(Boolean)); break;
      case 'removeClass': target.classList.remove.apply(target.classList, String(args[0] || '').split(/\s+/).filter(Boolean)); break;
      case 'toggleClass': target.classList.toggle(args[0]); break;
      case 'attr': target.setAttribute(args[0], args[1]); break;
      case 'removeAttr': target.removeAttribute(args[0]); break;
      case 'prop': target[args[0]] = args[1]; break;
      case 'val': target.value = args[0]; break;
      case 'focus': target.focus(); break;
      case 'trigger': target.dispatchEvent(new Event(args[0], { bubbles: true })); break;
      default: break;
    }
  }

  function showMessage(wrapper, html, type, clear) {
    var host = wrapper && wrapper !== document.body ? wrapper : document.querySelector('[data-drupal-messages]');
    if (!host) {
      host = document.createElement('div');
      host.className = 'r-messages';
      host.setAttribute('data-drupal-messages', '');
      var main = document.querySelector('main') || document.body;
      main.insertBefore(host, main.firstChild);
    }
    if (clear) {
      host.innerHTML = '';
    }
    var box = document.createElement('div');
    box.className = 'r-message r-message--' + type;
    box.setAttribute('role', type === 'error' ? 'alert' : 'status');
    var p = document.createElement('p');
    p.className = 'r-message__text';
    p.innerHTML = html;
    box.appendChild(p);
    host.appendChild(box);
  }

  htmx.defineExtension('rupal', {
    handleSwap: function (style, target, fragment) {
      var nodes;
      switch (style) {
        case 'r-replace':
          nodes = nodesOf(fragment);
          target.replaceWith.apply(target, nodes);
          return elementsOf(nodes);
        case 'r-html':
          nodes = nodesOf(fragment);
          target.replaceChildren.apply(target, nodes);
          return elementsOf(nodes);
        case 'r-append':
          nodes = nodesOf(fragment);
          target.append.apply(target, nodes);
          return elementsOf(nodes);
        case 'r-prepend':
          nodes = nodesOf(fragment);
          target.prepend.apply(target, nodes);
          return elementsOf(nodes);
        case 'r-before':
          nodes = nodesOf(fragment);
          target.before.apply(target, nodes);
          return elementsOf(nodes);
        case 'r-after':
          nodes = nodesOf(fragment);
          target.after.apply(target, nodes);
          return elementsOf(nodes);
        case 'r-dialog': {
          nodes = elementsOf(nodesOf(fragment));
          var dialog = nodes[0];
          var old = dialog && document.getElementById(dialog.id);
          if (old) {
            if (old.open) {
              old.close();
            }
            old.replaceWith(dialog);
          } else if (dialog) {
            target.appendChild(dialog);
          }
          if (dialog) {
            window.setTimeout(function () { openDialog(dialog); }, 0);
          }
          return nodes;
        }
        case 'r-dialog-close':
          if (target.tagName === 'DIALOG') {
            closeDialog(target, attr(fragment, 'data-persist') === '1');
          }
          return [];
        case 'r-dialog-title': {
          var title = target.querySelector('.r-dialog__title');
          if (title) {
            title.textContent = textOf(fragment);
          }
          return [];
        }
        case 'r-value':
          target.value = textOf(fragment);
          return [];
        case 'r-message':
          showMessage(target, (fragment.content || fragment).innerHTML || textOf(fragment), attr(fragment, 'data-type') || 'status', attr(fragment, 'data-clear') === '1');
          return [];
        case 'r-announce':
          Rupal.announce(textOf(fragment), attr(fragment, 'data-priority'));
          return [];
        case 'r-focus-first': {
          var first = target.querySelector('input:not([type="hidden"]), select, textarea, button, a[href], [tabindex]:not([tabindex="-1"])');
          (first || target).focus();
          return [];
        }
        case 'r-scroll-top':
          target.scrollIntoView({ block: 'start' });
          return [];
        case 'r-changed':
          target.classList.add('r-changed');
          return [];
        case 'r-invoke':
          invoke(target, attr(fragment, 'data-method'), JSON.parse(attr(fragment, 'data-args') || '[]'));
          return [];
        case 'r-css': {
          var css = JSON.parse(attr(fragment, 'data-css') || '{}');
          Object.keys(css).forEach(function (k) { target.style.setProperty(k, css[k]); });
          return [];
        }
        case 'r-command':
          // A module's own command: an event that the module's JS handles.
          document.dispatchEvent(new CustomEvent('rupal:command', {
            detail: { command: attr(fragment, 'data-command'), data: JSON.parse(textOf(fragment) || 'null') },
          }));
          return [];
        default:
          return false;
      }
    },
  });
  // The extension applies to the whole page.
  document.addEventListener('DOMContentLoaded', function () {
    if (!document.body.hasAttribute('hx-ext')) {
      document.body.setAttribute('hx-ext', 'rupal');
    }
  });

  // Before a main swap: drop the messages of the previous AJAX request.
  document.addEventListener('htmx:beforeSwap', function () {
    document.querySelectorAll('[data-r-ajax-messages]').forEach(function (m) { m.remove(); });
  });
  // "Add another item": focus the new item (`.ajax-new-content`).
  document.addEventListener('htmx:afterSettle', function (e) {
    var target = e.detail.target;
    var root = target && target.isConnected ? target : document;
    var fresh = root.querySelector && root.querySelector('.ajax-new-content');
    if (fresh) {
      var input = fresh.querySelector('input:not([type="hidden"]), select, textarea');
      if (input) {
        input.focus();
      }
      fresh.classList.remove('ajax-new-content');
    }
  });
  // A failed request: say so instead of doing nothing.
  document.addEventListener('htmx:responseError', function (e) {
    var status = e.detail.xhr ? e.detail.xhr.status : 0;
    Rupal.announce('The request failed (' + status + ').', 'assertive');
    showMessage(null, 'The request failed (HTTP ' + status + ').', 'error', false);
  });

  // Progress: a throbber next to the triggering element, a bar for uploads.
  document.addEventListener('htmx:beforeRequest', function (e) {
    var elt = e.detail.elt;
    if (!elt || !elt.getAttribute) {
      return;
    }
    var kind = elt.getAttribute('data-r-ajax-progress') || 'throbber';
    if (kind === 'none') {
      return;
    }
    var indicator = document.createElement(kind === 'bar' ? 'progress' : 'span');
    indicator.className = 'r-ajax-progress r-ajax-progress--' + kind;
    indicator.setAttribute('data-r-ajax-progress-for', elt.id || '');
    if (kind === 'bar') {
      indicator.max = 100;
      indicator.setAttribute('aria-label', elt.getAttribute('data-r-ajax-message') || 'Uploading');
    } else {
      indicator.setAttribute('role', 'status');
      var label = document.createElement('span');
      label.className = 'r-visually-hidden';
      label.textContent = elt.getAttribute('data-r-ajax-message') || 'Please wait...';
      indicator.appendChild(label);
    }
    elt.insertAdjacentElement('afterend', indicator);
    elt.setAttribute('aria-busy', 'true');
    e.detail.rupalIndicator = indicator;
  });
  document.addEventListener('htmx:xhr:progress', function (e) {
    var elt = e.detail.elt;
    var bar = elt && elt.nextElementSibling;
    if (bar && bar.tagName === 'PROGRESS' && e.detail.lengthComputable) {
      bar.value = Math.round((e.detail.loaded / e.detail.total) * 100);
    }
  });
  document.addEventListener('htmx:afterRequest', function (e) {
    var elt = e.detail.elt;
    if (!elt || !elt.removeAttribute) {
      return;
    }
    elt.removeAttribute('aria-busy');
    var next = elt.nextElementSibling;
    if (next && next.classList.contains('r-ajax-progress')) {
      next.remove();
    }
  });

  // `use-ajax` links and buttons: Drupal's dialog links (`data-dialog-type`,
  // `data-dialog-options`, `data-dialog-renderer`).
  function wrapperFormat(el) {
    var type = el.getAttribute('data-dialog-type') || 'ajax';
    var renderer = el.getAttribute('data-dialog-renderer');
    return 'drupal_' + type + (renderer ? '.' + renderer : '');
  }
  function ajaxUrl(href, format) {
    // A path with a `nojs` segment answers AJAX at `ajax` (Drupal's rule).
    var url = new URL(href.replace(/\/nojs(\/|$|\?|#)/, '/ajax$1'), window.location.href);
    url.searchParams.set('_wrapper_format', format);
    return url.pathname + url.search;
  }
  Rupal.modules.push(function useAjax(root) {
    Rupal.once('use-ajax', Rupal.find(root, 'a.use-ajax, button.use-ajax'), function (el) {
      if (el.hasAttribute('hx-post') || el.hasAttribute('hx-get')) {
        return;
      }
      el.addEventListener('click', function (e) {
        var href = el.getAttribute('href') || el.getAttribute('data-url');
        if (!href) {
          return;
        }
        e.preventDefault();
        var values = { _drupal_ajax: '1' };
        var options = el.getAttribute('data-dialog-options');
        if (options) {
          try {
            var o = JSON.parse(options);
            Object.keys(o).forEach(function (k) { values['dialogOptions[' + k + ']'] = o[k]; });
          } catch (err) {
            // Not JSON: send no options.
          }
        }
        var method = (el.getAttribute('data-ajax-http-method') || 'POST').toUpperCase();
        htmx.ajax(method, ajaxUrl(href, wrapperFormat(el)), { source: el, swap: 'none', values: values });
      });
    });
  });

  // The Upload and Remove buttons of the managed file widgets whose markup
  // the file module writes itself (no `#ajax` attributes on it): the same
  // request as their `#ajax` settings (`ManagedFile::uploadAjaxCallback()`
  // replaces the AJAX wrapper).
  Rupal.modules.push(function managedFileButtons(root) {
    Rupal.find(root, 'input[type="submit"][name$="_upload_button"], input[type="submit"][name$="_remove_button"]').forEach(function (button) {
      if (button.hasAttribute('hx-post')) {
        return;
      }
      // A multi-value widget (FileWidget::processMultiple()) is replaced as
      // a whole: its wrapper `<div id="edit-<field>-ajax-wrapper">`.
      var multi = button.closest('.r-file-widget-multiple');
      var wrapper = multi && multi.parentElement && /-ajax-wrapper$/.test(multi.parentElement.id)
        ? multi.parentElement
        : button.closest('[id^="ajax-wrapper"]');
      var form = button.form;
      if (!wrapper || !form) {
        return;
      }
      var url = new URL(form.getAttribute('action') || window.location.pathname, window.location.href);
      url.searchParams.set('ajax_form', '1');
      url.searchParams.set('_wrapper_format', 'drupal_ajax');
      button.setAttribute('hx-post', url.pathname + url.search);
      button.setAttribute('hx-target', '#' + wrapper.id);
      button.setAttribute('hx-swap', 'outerHTML');
      button.setAttribute('hx-encoding', 'multipart/form-data');
      button.setAttribute('hx-vals', JSON.stringify({
        _drupal_ajax: '1',
        _triggering_element_name: button.name,
        _triggering_element_value: button.value,
      }));
      if (/_upload_button$/.test(button.name)) {
        button.setAttribute('data-r-ajax-progress', 'bar');
      }
      htmx.process(button);
    });
  });

  // Managed files: upload when a file is chosen; the Upload button stays for
  // browsers without JS.
  Rupal.modules.push(function autoUpload(root) {
    Rupal.once('auto-upload', Rupal.find(root, 'input[type="file"]'), function (input) {
      var wrapper = input.closest('.r-managed-file, .js-form-managed-file, .form-managed-file');
      if (!wrapper) {
        return;
      }
      var button = wrapper.querySelector('input[type="submit"][name$="_upload_button"], button[name$="_upload_button"]');
      if (!button || !button.hasAttribute('hx-post')) {
        return;
      }
      button.classList.add('r-js-hide');
      button.setAttribute('data-r-ajax-progress', 'bar');
      input.addEventListener('change', function () {
        if (input.files && input.files.length) {
          button.click();
        }
      });
    });
  });

  // htmx sends the form of the triggering element as multipart when the
  // form uploads files.
  Rupal.modules.push(function multipartForms(root) {
    Rupal.find(root, 'form[enctype="multipart/form-data"]').forEach(function (form) {
      if (!form.hasAttribute('hx-encoding')) {
        form.setAttribute('hx-encoding', 'multipart/form-data');
      }
    });
  });
})();
