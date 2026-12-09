// Rupal Base: BigPipe placeholders. Loaded with `async`, so it runs while the page streams.
// The server sends the page with `<span data-big-pipe-placeholder-id="...">`
// placeholders, then one `<template data-r-bigpipe="...">` per placeholder
// before `</body>`; each template's content replaces its placeholder.
// A template counts as complete when the parser has moved past it (it has
// a next sibling) or when the document is parsed. No Drupal JS, no JSON
// commands; content that htmx must know is processed after the swap.
(function () {
  'use strict';

  var done = false;

  function replace(template) {
    var id = template.getAttribute('data-r-bigpipe');
    var placeholders = document.querySelectorAll('[data-big-pipe-placeholder-id]');
    var target = null;
    for (var i = 0; i < placeholders.length; i++) {
      if (placeholders[i].getAttribute('data-big-pipe-placeholder-id') === id) {
        target = placeholders[i];
        break;
      }
    }
    var nodes = Array.prototype.slice.call(template.content.childNodes);
    template.remove();
    if (!target) {
      return;
    }
    target.replaceWith.apply(target, nodes);
    nodes.forEach(function (n) {
      if (n.nodeType !== 1) {
        return;
      }
      if (window.htmx) {
        window.htmx.process(n);
      }
      if (window.Rupal && window.Rupal.attach && document.readyState !== 'loading') {
        window.Rupal.attach(n);
      }
    });
  }

  function scan(all) {
    var templates = document.querySelectorAll('template[data-r-bigpipe]');
    for (var i = 0; i < templates.length; i++) {
      if (all || templates[i].nextSibling) {
        replace(templates[i]);
      }
    }
  }

  var observer = new MutationObserver(function () {
    if (!done) {
      scan(false);
    }
  });
  observer.observe(document.documentElement, { childList: true, subtree: true });
  function finish() {
    done = true;
    observer.disconnect();
    scan(true);
  }
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', finish);
  } else {
    finish();
  }
})();
