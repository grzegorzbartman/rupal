/*
 * Rupal Demo: the main navigation on narrow screens.
 * Without JS the navigation stays open; with JS a "Menu"
 * button shows and hides it below 48rem. Plain JS, no dependencies.
 */
(function () {
  'use strict';
  var query = window.matchMedia('(max-width: 47.99rem)');

  function setup(toggle) {
    var nav = document.getElementById(toggle.getAttribute('aria-controls'));
    if (!nav || toggle.dataset.dReady) {
      return;
    }
    toggle.dataset.dReady = '1';
    function apply() {
      var narrow = query.matches;
      toggle.hidden = !narrow;
      if (narrow) {
        nav.hidden = toggle.getAttribute('aria-expanded') !== 'true';
      } else {
        nav.hidden = false;
      }
    }
    toggle.addEventListener('click', function () {
      var open = toggle.getAttribute('aria-expanded') === 'true';
      toggle.setAttribute('aria-expanded', open ? 'false' : 'true');
      apply();
      if (!open) {
        var first = nav.querySelector('a');
        if (first) {
          first.focus();
        }
      }
    });
    document.addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && toggle.getAttribute('aria-expanded') === 'true' && query.matches) {
        toggle.setAttribute('aria-expanded', 'false');
        apply();
        toggle.focus();
      }
    });
    if (query.addEventListener) {
      query.addEventListener('change', apply);
    }
    apply();
  }

  function init() {
    document.querySelectorAll('.d-nav-toggle[aria-controls]').forEach(setup);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
