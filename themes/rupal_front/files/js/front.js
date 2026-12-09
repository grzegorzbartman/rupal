// Rupal Front: the mobile menu. Plain JS,
// no jQuery, no Drupal behaviors. Without JS the navigation stays visible;
// with JS a "Menu" button shows and hides it on narrow screens.
(function () {
  'use strict';

  var NARROW = '(max-width: 47.99rem)';

  function setup(root) {
    var toggle = root.querySelector('.r-nav-toggle');
    if (!toggle || toggle.hasAttribute('data-r-ready')) {
      return;
    }
    var nav = document.getElementById(toggle.getAttribute('aria-controls'));
    if (!nav) {
      return;
    }
    toggle.setAttribute('data-r-ready', '');
    var query = window.matchMedia(NARROW);

    function open(state) {
      toggle.setAttribute('aria-expanded', state ? 'true' : 'false');
      nav.classList.toggle('r-site-nav--open', state);
    }
    function sync() {
      // The button exists only on narrow screens; on wide screens the
      // navigation is always shown.
      toggle.hidden = !query.matches;
      nav.classList.toggle('r-site-nav--collapsible', query.matches);
      if (!query.matches) {
        open(false);
      }
    }
    toggle.addEventListener('click', function () {
      open(toggle.getAttribute('aria-expanded') !== 'true');
    });
    document.addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && toggle.getAttribute('aria-expanded') === 'true') {
        open(false);
        toggle.focus();
      }
    });
    document.addEventListener('click', function (e) {
      if (toggle.getAttribute('aria-expanded') === 'true' && !nav.contains(e.target) && !toggle.contains(e.target)) {
        open(false);
      }
    });
    if (query.addEventListener) {
      query.addEventListener('change', sync);
    }
    sync();
  }

  document.addEventListener('DOMContentLoaded', function () { setup(document); });
})();
