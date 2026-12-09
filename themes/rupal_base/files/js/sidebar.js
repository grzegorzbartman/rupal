// The Navigation sidebar of Rupal Admin and Rupal Front (templates/navigation-sidebar.html.jinja). Plain JS, no
// Drupal behaviors; nothing happens on a page without the sidebar. Wide
// screens: collapse/expand (stored in localStorage under
// `rupal.admin.sidebar`; the template applies it before the first paint),
// one open flyout at a time, closed by Escape and by a click outside. Narrow
// screens: the drawer (top bar button, close button, overlay, Escape), with
// the page scroll locked while it is open. Items with children are `details`
// elements, so they open and close without this script too.
(function () {
  'use strict';
  var KEY = 'rupal.admin.sidebar';
  var wide = window.matchMedia('(min-width: 64rem)');

  function store(value) {
    try {
      window.localStorage.setItem(KEY, value);
    } catch (e) {
      // Storage blocked: the state lasts for this page only.
    }
  }

  document.addEventListener('DOMContentLoaded', function () {
    var root = document.documentElement;
    var sidebar = document.getElementById('r-admin-sidebar');
    var open = document.querySelector('[data-r-sidebar-open]');
    if (!sidebar) {
      if (open) {
        open.hidden = true;
      }
      return;
    }
    var close = sidebar.querySelector('[data-r-sidebar-close]');
    var collapse = sidebar.querySelector('[data-r-sidebar-collapse]');
    var overlay = document.querySelector('[data-r-sidebar-overlay]');
    var disclosures = sidebar.querySelectorAll('[data-r-nav-disclosure]');

    // The CSS transitions of width, margin and drawer run only while this
    // class is set: a toggle animates, a page load or a resize does not.
    var animTimer = 0;
    function animate() {
      root.classList.add('r-sidebar-anim');
      window.clearTimeout(animTimer);
      animTimer = window.setTimeout(function () {
        root.classList.remove('r-sidebar-anim');
      }, 400);
    }

    function closeFlyouts(except) {
      disclosures.forEach(function (d) {
        if (d !== except && d.open) {
          d.open = false;
        }
      });
    }
    disclosures.forEach(function (d) {
      d.addEventListener('toggle', function () {
        if (d.open && wide.matches) {
          closeFlyouts(d);
        }
      });
    });

    // Collapse and expand (wide screens).
    function setCollapsed(collapsed) {
      if (collapsed) {
        root.setAttribute('data-r-sidebar', 'collapsed');
      } else {
        root.removeAttribute('data-r-sidebar');
      }
      if (collapse) {
        var label = collapse.getAttribute(collapsed ? 'data-label-expand' : 'data-label-collapse');
        collapse.setAttribute('aria-expanded', collapsed ? 'false' : 'true');
        var text = collapse.querySelector('[data-r-sidebar-collapse-label]');
        if (text && label) {
          text.textContent = label;
        }
      }
    }
    setCollapsed(root.getAttribute('data-r-sidebar') === 'collapsed');
    if (collapse) {
      collapse.addEventListener('click', function () {
        var collapsed = root.getAttribute('data-r-sidebar') !== 'collapsed';
        closeFlyouts(null);
        animate();
        setCollapsed(collapsed);
        store(collapsed ? 'collapsed' : 'expanded');
      });
    }

    // The drawer (narrow screens).
    function setDrawer(isOpen, instant) {
      if (!instant) {
        animate();
      }
      sidebar.classList.toggle('is-open', isOpen);
      if (overlay) {
        overlay.hidden = !isOpen;
      }
      if (open) {
        open.setAttribute('aria-expanded', isOpen ? 'true' : 'false');
      }
      document.body.style.overflow = isOpen ? 'hidden' : '';
      if (isOpen) {
        var first = sidebar.querySelector('a, summary, button');
        if (first) {
          first.focus();
        }
      } else if (open && !wide.matches) {
        open.focus();
      }
    }
    if (open) {
      open.addEventListener('click', function () {
        setDrawer(!sidebar.classList.contains('is-open'));
      });
    }
    if (close) {
      close.addEventListener('click', function () {
        setDrawer(false);
      });
    }
    if (overlay) {
      overlay.addEventListener('click', function () {
        setDrawer(false);
      });
    }
    wide.addEventListener('change', function () {
      if (sidebar.classList.contains('is-open')) {
        setDrawer(false, true);
      }
      closeFlyouts(null);
    });

    document.addEventListener('keydown', function (e) {
      if (e.key !== 'Escape') {
        return;
      }
      var openOne = sidebar.querySelector('[data-r-nav-disclosure][open]');
      if (openOne && wide.matches) {
        openOne.open = false;
        openOne.querySelector('summary').focus();
      } else if (sidebar.classList.contains('is-open')) {
        setDrawer(false);
      }
    });
    document.addEventListener('click', function (e) {
      if (wide.matches && !sidebar.contains(e.target)) {
        closeFlyouts(null);
      }
    });
  });
})();
