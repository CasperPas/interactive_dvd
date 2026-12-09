// Moves a highlight over the hero disc menu. The page works without this file:
// the four items are ordinary links, and the menu only adds the moving bar and keys.
(function () {
  'use strict';

  var menu = document.querySelector('[data-disc-menu]');
  if (!menu) return;

  var list = menu.querySelector('.disc-items');
  var items = Array.prototype.slice.call(menu.querySelectorAll('.disc-items a'));
  if (!list || items.length === 0) return;

  // Without matchMedia, treat the visitor as preferring reduced motion: no intro sweep.
  var reduceMotion = window.matchMedia ?
    window.matchMedia('(prefers-reduced-motion: reduce)') : { matches: true };
  var bar = document.createElement('span');
  bar.className = 'menu-bar';
  bar.setAttribute('aria-hidden', 'true');

  var current = 0;
  var introSteps = [];
  var introTimer = 0;

  // Put the bar over item `index`, measured from the menu's padding edge.
  function place(index) {
    var item = items[index];
    if (!item) return;
    var menuBox = menu.getBoundingClientRect();
    var itemBox = item.getBoundingClientRect();
    var listBox = list.getBoundingClientRect();
    var left = listBox.left - menuBox.left - menu.clientLeft;
    var top = itemBox.top - menuBox.top - menu.clientTop;
    bar.style.left = left + 'px';
    bar.style.width = listBox.width + 'px';
    bar.style.height = itemBox.height + 'px';
    bar.style.transform = 'translateY(' + top + 'px)';
    items.forEach(function (el, i) {
      el.classList.toggle('is-current', i === index);
    });
    current = index;
  }

  // A short sweep down the menu on load, like a DVD menu waiting for input.
  // It stops at the first key, pointer or focus change, and never runs with reduced motion.
  function stopIntro() {
    introSteps = [];
    window.clearTimeout(introTimer);
    introTimer = 0;
  }

  function runIntro() {
    if (introSteps.length === 0) return;
    place(introSteps.shift());
    introTimer = window.setTimeout(runIntro, 650);
  }

  document.documentElement.classList.add('js');
  menu.appendChild(bar);
  place(0);

  if (!reduceMotion.matches) {
    introSteps = [1, 2, 3, 0];
    introTimer = window.setTimeout(runIntro, 700);
  }

  // Arrow keys work only when focus is inside the menu, so page scrolling is not taken elsewhere.
  menu.addEventListener('keydown', function (event) {
    // Browser shortcuts (Alt+Left for Back, Cmd or Ctrl with arrows) keep their meaning.
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    stopIntro();
    var index = items.indexOf(document.activeElement);
    if (index < 0) index = current;
    var next = null;
    switch (event.key) {
      case 'ArrowDown':
      case 'ArrowRight':
        next = (index + 1) % items.length;
        break;
      case 'ArrowUp':
      case 'ArrowLeft':
        next = (index - 1 + items.length) % items.length;
        break;
      case 'Home':
        next = 0;
        break;
      case 'End':
        next = items.length - 1;
        break;
      default:
        return;
    }
    event.preventDefault();
    items[next].focus();
    place(next);
  });

  menu.addEventListener('focusin', function (event) {
    stopIntro();
    var index = items.indexOf(event.target);
    if (index >= 0) place(index);
  });

  items.forEach(function (item, index) {
    item.addEventListener('pointerenter', function (event) {
      if (event.pointerType !== 'mouse') return;
      stopIntro();
      place(index);
    });
    item.addEventListener('pointerdown', function () {
      stopIntro();
      place(index);
    });
  });

  window.addEventListener('resize', function () {
    place(current);
  });
})();
