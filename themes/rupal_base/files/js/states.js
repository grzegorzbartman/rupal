// Rupal Base: form states (`#states`). Reads the JSON of
// `data-drupal-states` that the form API puts on an element:
//
//   {"visible": {":input[name=\"type\"]": {"value": "custom"}}}
//   {"required": [{"#edit-a": {"checked": true}}, "or", {"#edit-b": {"checked": true}}]}
//
// States: visible/invisible, required/optional, enabled/disabled,
// checked/unchecked, expanded/collapsed (open/closed), readonly/readwrite,
// a `!` prefix inverts. Conditions: value (string, list, {regex}),
// checked, empty/filled, visible, collapsed; a list of conditions with
// "or"/"xor" between them. jQuery's `:input` selector becomes
// `input, select, textarea, button`. Without JS every element shows.
(function () {
  'use strict';

  var Rupal = window.Rupal = window.Rupal || { modules: [] };

  var ALIASES = {
    enabled: '!disabled',
    invisible: '!visible',
    invalid: '!valid',
    untouched: '!touched',
    optional: '!required',
    filled: '!empty',
    unchecked: '!checked',
    irrelevant: '!relevant',
    expanded: '!collapsed',
    open: '!collapsed',
    closed: 'collapsed',
    readwrite: '!readonly',
  };

  // `!x` => ['x', true]; aliases resolved.
  function normalize(name) {
    var invert = false;
    while (name.charAt(0) === '!') {
      invert = !invert;
      name = name.slice(1);
    }
    if (ALIASES[name]) {
      var a = ALIASES[name];
      if (a.charAt(0) === '!') {
        invert = !invert;
        a = a.slice(1);
      }
      name = a;
    }
    return [name, invert];
  }

  // jQuery's `:input` pseudo selector in plain CSS.
  function cssSelector(selector) {
    return selector.split(',').map(function (part) {
      part = part.trim();
      if (part.indexOf(':input') < 0) {
        return part;
      }
      return ['input', 'select', 'textarea', 'button'].map(function (tag) {
        return part.replace(/:input/g, tag);
      }).join(', ');
    }).join(', ');
  }

  function elements(selector) {
    try {
      return Array.prototype.slice.call(document.querySelectorAll(cssSelector(selector)));
    } catch (e) {
      return [];
    }
  }

  function valueOf(els) {
    // Radios: the checked one; checkboxes of one name: the checked values.
    var radios = els.filter(function (e) { return e.type === 'radio'; });
    if (radios.length) {
      var checked = radios.filter(function (e) { return e.checked; })[0];
      return checked ? checked.value : '';
    }
    var el = els[0];
    if (!el) {
      return '';
    }
    if (el.type === 'checkbox') {
      return el.checked ? el.value : '';
    }
    if (el.tagName === 'SELECT' && el.multiple) {
      return Array.prototype.filter.call(el.options, function (o) { return o.selected; }).map(function (o) { return o.value; });
    }
    return el.value;
  }

  function compareValue(actual, expected) {
    if (expected && typeof expected === 'object' && !Array.isArray(expected)) {
      if (expected.regex) {
        return new RegExp(expected.regex).test(String(actual));
      }
      if (expected.pattern) {
        return new RegExp(expected.pattern).test(String(actual));
      }
      return false;
    }
    if (Array.isArray(expected)) {
      return expected.some(function (x) { return compareValue(actual, x); });
    }
    if (Array.isArray(actual)) {
      return actual.indexOf(String(expected)) >= 0;
    }
    return String(actual) === String(expected);
  }

  // One trigger of one selector.
  function trigger(selector, name, expected) {
    var n = normalize(name);
    var els = elements(selector);
    if (!els.length) {
      return null;
    }
    var result;
    switch (n[0]) {
      case 'value':
        result = compareValue(valueOf(els), expected);
        return n[1] ? !result : result;
      case 'checked':
        result = els.some(function (e) { return e.checked; });
        break;
      case 'empty':
        result = String(valueOf(els) || '') === '';
        break;
      case 'visible':
        result = els.some(function (e) { return e.offsetParent !== null; });
        break;
      case 'collapsed':
        result = els.some(function (e) { var d = e.closest('details'); return d ? !d.open : false; });
        break;
      case 'disabled':
        result = els.some(function (e) { return e.disabled; });
        break;
      default:
        return null;
    }
    if (n[1]) {
      result = !result;
    }
    // `{"checked": false}` asks for the opposite.
    return expected === false || expected === 0 || expected === '0' ? !result : result;
  }

  // A condition: {selector: {trigger: value, ...}, ...} (all must hold) or a
  // list with "and"/"or"/"xor" between the items. A list without an operator
  // is "or" (Drupal's states.js: the visible states of an operator list such
  // as NumericFilter's value and min/max).
  function evaluate(condition) {
    if (Array.isArray(condition)) {
      var op = 'or';
      var result = null;
      condition.forEach(function (item) {
        if (typeof item === 'string') {
          op = item.toLowerCase();
          return;
        }
        var r = evaluate(item);
        if (r === null) {
          return;
        }
        if (result === null) {
          result = r;
        } else if (op === 'or') {
          result = result || r;
        } else if (op === 'xor') {
          result = result !== r;
        } else {
          result = result && r;
        }
      });
      return result;
    }
    if (!condition || typeof condition !== 'object') {
      return null;
    }
    var all = null;
    Object.keys(condition).forEach(function (selector) {
      var triggers = condition[selector];
      if (Array.isArray(triggers)) {
        // A list of trigger objects for one selector: any of them.
        var any = triggers.map(function (t) {
          var inner = {};
          inner[selector] = t;
          return evaluate(inner);
        }).some(Boolean);
        all = all === null ? any : all && any;
        return;
      }
      Object.keys(triggers).forEach(function (name) {
        var r = trigger(selector, name, triggers[name]);
        if (r !== null) {
          all = all === null ? r : all && r;
        }
      });
    });
    return all;
  }

  // The element's own wrapper: a form item, or the element itself when it
  // is a container (Rupal's `container` template prints `r-container-element`,
  // not Drupal's `js-form-wrapper`; without it a container with `#states`
  // inside a `<details>` hid the whole details). A fieldset of
  // radios or checkboxes carries the `#states` of its element: it is its own
  // wrapper (else an exposed filter's `remember_roles` hid the whole Views UI
  // options form).
  function wrapperOf(el) {
    return el.closest('.r-form-item, .r-container-element, .js-form-item, .js-form-submit, .js-form-wrapper, .form-wrapper, fieldset') || el;
  }
  function labelOf(el) {
    var wrapper = wrapperOf(el);
    return el.id ? wrapper.querySelector('label[for="' + CSS.escape(el.id) + '"]') : wrapper.querySelector('label, legend');
  }

  function apply(el, state, on) {
    var target = el.matches('input, select, textarea, button') ? el : null;
    var inputs = target ? [target] : Array.prototype.slice.call(el.querySelectorAll('input, select, textarea, button'));
    switch (state) {
      case 'visible': {
        var w = wrapperOf(el);
        w.hidden = !on;
        w.classList.toggle('r-states-hidden', !on);
        break;
      }
      case 'required': {
        inputs.forEach(function (i) {
          if (on) {
            i.setAttribute('required', 'required');
            i.setAttribute('aria-required', 'true');
          } else {
            i.removeAttribute('required');
            i.removeAttribute('aria-required');
          }
        });
        var l = labelOf(el);
        if (l) {
          l.classList.toggle('r-label--required', on);
        }
        break;
      }
      case 'disabled':
        inputs.forEach(function (i) { i.disabled = on; });
        wrapperOf(el).classList.toggle('r-form-item--disabled', on);
        break;
      case 'readonly':
        inputs.forEach(function (i) { i.readOnly = on; });
        break;
      case 'checked':
        inputs.forEach(function (i) {
          if (i.checked !== on) {
            i.checked = on;
            i.dispatchEvent(new Event('change', { bubbles: true }));
          }
        });
        break;
      case 'collapsed': {
        var d = el.tagName === 'DETAILS' ? el : el.closest('details');
        if (d) {
          d.open = !on;
        }
        break;
      }
      default:
        break;
    }
  }

  var dependents = [];
  function update() {
    dependents.forEach(function (dep) {
      if (!dep.el.isConnected) {
        return;
      }
      Object.keys(dep.states).forEach(function (raw) {
        var n = normalize(raw);
        var r = evaluate(dep.states[raw]);
        if (r === null) {
          return;
        }
        apply(dep.el, n[0], n[1] ? !r : r);
      });
    });
  }

  Rupal.modules.push(function states(root) {
    var added = false;
    Rupal.once('states', Rupal.find(root, '[data-drupal-states]'), function (el) {
      var states;
      try {
        states = JSON.parse(el.getAttribute('data-drupal-states'));
      } catch (e) {
        return;
      }
      dependents = dependents.filter(function (d) { return d.el.isConnected; });
      dependents.push({ el: el, states: states });
      added = true;
    });
    if (added) {
      update();
    }
  });
  document.addEventListener('change', update);
  document.addEventListener('input', update);
  document.addEventListener('toggle', update, true);
  Rupal.states = { evaluate: evaluate, update: update };
})();
