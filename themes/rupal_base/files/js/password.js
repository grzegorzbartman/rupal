// Rupal Base: password strength and confirmation for the
// `password_confirm` element (`data-r-password`: the translated texts of
// the form API's password settings). Rupal's own measure: 0-100, lowered
// for a missing lower case letter, upper case letter, digit or
// punctuation, for fewer than 12 characters and for the user name. Without
// JS the two fields work and the server checks that they match.
(function () {
  'use strict';

  var Rupal = window.Rupal = window.Rupal || { modules: [] };

  function evaluate(password, settings) {
    var tips = [];
    var strength = 100;
    var checks = [
      [/[a-z]/, settings.addLowerCase || 'Add lowercase letters'],
      [/[A-Z]/, settings.addUpperCase || 'Add uppercase letters'],
      [/[0-9]/, settings.addNumbers || 'Add numbers'],
      [/[^a-zA-Z0-9]/, settings.addPunctuation || 'Add punctuation'],
    ];
    var missing = 0;
    checks.forEach(function (c) {
      if (!c[0].test(password)) {
        tips.push(c[1]);
        missing += 1;
      }
    });
    if (password.length < 12) {
      tips.unshift(settings.tooShort || 'Make it at least 12 characters');
      strength -= (12 - password.length) * 5 + 5;
    }
    strength -= missing * 12;
    var username = (settings.username || '').toLowerCase();
    if (username && password.toLowerCase() === username) {
      tips.push(settings.sameAsUsername || 'Make it different from your username');
      strength = 5;
    }
    strength = Math.max(0, Math.min(100, strength));
    var level;
    if (strength < 60) {
      level = ['weak', settings.weak || 'Weak'];
    } else if (strength < 70) {
      level = ['fair', settings.fair || 'Fair'];
    } else if (strength < 80) {
      level = ['good', settings.good || 'Good'];
    } else {
      level = ['strong', settings.strong || 'Strong'];
    }
    return { strength: strength, tips: tips, level: level[0], text: level[1] };
  }
  Rupal.passwordStrength = evaluate;

  Rupal.modules.push(function password(root) {
    Rupal.once('password', Rupal.find(root, '[data-r-password]'), function (wrapper) {
      var settings;
      try {
        settings = JSON.parse(wrapper.getAttribute('data-r-password'));
      } catch (e) {
        settings = {};
      }
      var pass1 = wrapper.querySelector('input.password-field, input[name$="[pass1]"]');
      var pass2 = wrapper.querySelector('input.password-confirm, input[name$="[pass2]"]');
      if (!pass1 || !pass2) {
        return;
      }
      var strength = document.createElement('div');
      strength.className = 'r-password-strength';
      strength.hidden = true;
      var meter = document.createElement('meter');
      meter.min = 0;
      meter.max = 100;
      meter.low = 60;
      meter.high = 80;
      meter.optimum = 100;
      meter.id = pass1.id + '--strength';
      var title = document.createElement('label');
      title.htmlFor = meter.id;
      title.textContent = (settings.strengthTitle || 'Password strength:') + ' ';
      var text = document.createElement('span');
      text.className = 'r-password-strength__text';
      text.setAttribute('aria-live', 'polite');
      title.appendChild(text);
      var tips = document.createElement('ul');
      tips.className = 'r-password-strength__tips';
      strength.append(title, meter, tips);
      if (settings.showStrengthIndicator !== false) {
        pass1.insertAdjacentElement('afterend', strength);
      }
      var confirm = document.createElement('div');
      confirm.className = 'r-password-confirm';
      confirm.setAttribute('aria-live', 'polite');
      confirm.hidden = true;
      pass2.insertAdjacentElement('afterend', confirm);
      pass1.setAttribute('aria-describedby', [pass1.getAttribute('aria-describedby'), meter.id].filter(Boolean).join(' '));

      function update() {
        if (pass1.value === '') {
          strength.hidden = true;
        } else {
          var r = evaluate(pass1.value, settings);
          strength.hidden = false;
          meter.value = r.strength;
          text.textContent = r.text;
          strength.setAttribute('data-level', r.level);
          tips.textContent = '';
          r.tips.forEach(function (t) {
            var li = document.createElement('li');
            li.textContent = t;
            tips.appendChild(li);
          });
        }
        if (pass2.value === '') {
          confirm.hidden = true;
        } else {
          var ok = pass1.value === pass2.value;
          confirm.hidden = false;
          confirm.className = 'r-password-confirm r-password-confirm--' + (ok ? 'ok' : 'error');
          confirm.textContent = (settings.confirmTitle || 'Passwords match:') + ' ' + (ok ? settings.confirmSuccess || 'yes' : settings.confirmFailure || 'no');
        }
      }
      pass1.addEventListener('input', update);
      pass2.addEventListener('input', update);
    });
  });
})();
