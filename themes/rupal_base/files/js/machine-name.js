// Rupal Base: machine names. A machine name field
// (`data-r-machine-name`, JSON: source, target, suffix, label,
// replace_pattern, replace, maxlength, field_prefix, field_suffix,
// standalone) follows its source field while it is new: the value is the
// source in lower case, without accents, with every run of characters
// outside `replace_pattern` replaced. The field is hidden behind a
// "Machine name: x [Edit]" line next to the source. The server validates
// the name as before; without JS the field is a plain text field.
(function () {
  'use strict';

  var Rupal = window.Rupal = window.Rupal || { modules: [] };

  function transliterate(text, settings) {
    var out = String(text).normalize('NFKD').replace(/[̀-ͯ]/g, '').toLowerCase();
    if (settings.replace_pattern) {
      try {
        out = out.replace(new RegExp(settings.replace_pattern, 'g'), settings.replace || '_');
      } catch (e) {
        out = out.replace(/[^a-z0-9_]+/g, '_');
      }
    }
    var max = parseInt(settings.maxlength, 10);
    if (max > 0) {
      out = out.slice(0, max);
    }
    return out;
  }
  Rupal.transliterate = transliterate;

  Rupal.modules.push(function machineName(root) {
    Rupal.once('machine-name', Rupal.find(root, '[data-r-machine-name]'), function (target) {
      var settings;
      try {
        settings = JSON.parse(target.getAttribute('data-r-machine-name'));
      } catch (e) {
        return;
      }
      var source = settings.source ? document.querySelector(settings.source) : null;
      if (!source) {
        return;
      }
      var wrapper = target.closest('.r-form-item, .js-form-item') || target;
      // An existing name or a form with errors: leave the field visible.
      if (target.value !== '' || target.disabled || target.readOnly || target.getAttribute('aria-invalid') === 'true') {
        return;
      }
      var suffix = settings.suffix ? document.querySelector(settings.suffix) : null;
      if (!suffix) {
        suffix = document.createElement('small');
        source.insertAdjacentElement('afterend', suffix);
      }
      suffix.classList.add('r-machine-name');
      suffix.textContent = '';
      var labelText = (settings.label || 'Machine name') + ': ';
      var label = document.createElement('span');
      label.className = 'r-machine-name__label';
      label.textContent = labelText;
      var value = document.createElement('span');
      value.className = 'r-machine-name__value';
      value.setAttribute('aria-live', 'polite');
      var edit = document.createElement('button');
      edit.type = 'button';
      edit.className = 'r-link-button r-machine-name__edit';
      edit.textContent = 'Edit';
      edit.setAttribute('aria-label', 'Edit ' + (settings.label || 'machine name'));
      suffix.append(' ', label, value, ' ', edit);
      suffix.hidden = true;
      wrapper.hidden = true;
      var sync = function () {
        var name = transliterate(source.value, settings);
        target.value = name;
        value.textContent = (settings.field_prefix || '') + name + (settings.field_suffix || '');
        suffix.hidden = name === '';
      };
      source.addEventListener('input', sync);
      edit.addEventListener('click', function () {
        source.removeEventListener('input', sync);
        wrapper.hidden = false;
        suffix.hidden = true;
        target.focus();
      });
      sync();
    });
  });
})();
