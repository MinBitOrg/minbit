// SPDX-License-Identifier: AGPL-3.0-or-later
// Progressive enhancement only. Without this script the page shows the finished mark,
// every illustration complete, and the full heartbeat step list.
//
// Motion rule from the MinBit design system: the bit is the only thing that moves,
// and it moves in steps, never with easing.
(function () {
  "use strict";

  var doc = document.documentElement;
  doc.classList.add("js");
  var SVG = "http://www.w3.org/2000/svg";

  // ------------------------------------------------------------------
  // 1. The build: the mark assembles, square by square, as the page is read.
  //    64 steps over the page. The bit steps left, centre, right, centre;
  //    on each left or right step it places one square of that figure.
  // ------------------------------------------------------------------
  var builds = document.querySelectorAll("[data-build]");
  var counts = document.querySelectorAll("[data-build-count]");
  var wheres = document.querySelectorAll("[data-build-where]");
  var outro = document.querySelector("[data-build-outro]");
  var sections = document.querySelectorAll("main [data-name]");
  var tocLinks = document.querySelectorAll(".toc a");
  var PER_FIGURE = 16;
  // Reduced motion: keep the finished, static mark; still track the current section.
  var still = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var STEPS = PER_FIGURE * 4;

  // One figure, bottom-up: six body rows, then the head arriving on top.
  function figureCells(x0) {
    var cells = [];
    var rows = [8, 7, 6, 5, 4, 3, 1, 0];
    for (var r = 0; r < rows.length; r++) {
      cells.push([x0, rows[r]]);
      cells.push([x0 + 1, rows[r]]);
    }
    return cells;
  }

  function rect(cls, x, y, w, h) {
    var el = document.createElementNS(SVG, "rect");
    el.setAttribute("class", cls);
    el.setAttribute("x", x); el.setAttribute("y", y);
    el.setAttribute("width", w); el.setAttribute("height", h);
    return el;
  }

  var rigs = [];
  for (var b = 0; !still && b < builds.length; b++) {
    var svg = builds[b];
    while (svg.firstChild) svg.removeChild(svg.firstChild);
    var rig = { left: [], right: [], bit: rect("b-bit", 4, 5, 2, 2) };
    var l = figureCells(0), r = figureCells(8);
    for (var i = 0; i < PER_FIGURE; i++) {
      // 1.02 wide so neighbouring squares leave no hairline between them
      rig.left.push(svg.appendChild(rect("b-ink", l[i][0], l[i][1], 1.02, 1.02)));
      rig.right.push(svg.appendChild(rect("b-ink", r[i][0], r[i][1], 1.02, 1.02)));
    }
    svg.appendChild(rig.bit);
    rigs.push(rig);
  }

  var lastStep = -1, lastSection = "";

  function currentSection() {
    var line = window.innerHeight * 0.4, found = sections[0];
    for (var i = 0; i < sections.length; i++) {
      if (sections[i].getBoundingClientRect().top <= line) found = sections[i];
    }
    return found;
  }

  function renderBuild() {
    var max = doc.scrollHeight - window.innerHeight;
    var p = max > 0 ? Math.min(1, Math.max(0, window.scrollY / max)) : 1;
    var step = p > 0.995 ? STEPS : Math.min(STEPS - 1, Math.floor(p * STEPS));

    if (step !== lastStep && rigs.length) {
      lastStep = step;
      var placedLeft = Math.floor((step + 3) / 4);
      var placedRight = Math.floor((step + 1) / 4);
      var phase = step % 4; // 1 = left, 3 = right, 0 and 2 = centre
      var bitX = step === STEPS ? 4 : phase === 1 ? 2 : phase === 3 ? 6 : 4;
      for (var k = 0; k < rigs.length; k++) {
        for (var i = 0; i < PER_FIGURE; i++) {
          rigs[k].left[i].style.visibility = i < placedLeft ? "visible" : "hidden";
          rigs[k].right[i].style.visibility = i < placedRight ? "visible" : "hidden";
        }
        rigs[k].bit.setAttribute("x", bitX);
      }
      var placed = placedLeft + placedRight;
      var text = step === STEPS ? "[ok] 32/32 built" : "[run] " + (placed < 10 ? "0" : "") + placed + "/32";
      for (var c = 0; c < counts.length; c++) counts[c].textContent = text;
      if (outro) outro.hidden = step !== STEPS;
    }

    var sec = lastStep === STEPS ? sections[sections.length - 1] : currentSection();
    var name = sec ? sec.getAttribute("data-name") : "";
    var where = !still && lastStep === 0 ? "scroll to build" : name;
    for (var w = 0; w < wheres.length; w++) {
      if (wheres[w].textContent !== where) wheres[w].textContent = where;
    }
    if (name !== lastSection) {
      lastSection = name;
      var id = sec && sec.id ? "#" + sec.id : "";
      for (var t = 0; t < tocLinks.length; t++) {
        if (tocLinks[t].getAttribute("href") === id) tocLinks[t].setAttribute("aria-current", "true");
        else tocLinks[t].removeAttribute("aria-current");
      }
    }
  }

  if (sections.length) {
    var queued = false;
    var onScroll = function () {
      if (queued) return;
      queued = true;
      window.requestAnimationFrame(function () { queued = false; renderBuild(); });
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", onScroll);
    renderBuild();
  }

  // ------------------------------------------------------------------
  // 2. Building in: each illustration places its pieces when it scrolls into view.
  // ------------------------------------------------------------------
  var arts = document.querySelectorAll(".art");
  if ("IntersectionObserver" in window) {
    var io = new IntersectionObserver(function (entries) {
      for (var i = 0; i < entries.length; i++) {
        if (entries[i].isIntersecting) {
          entries[i].target.classList.add("in");
          io.unobserve(entries[i].target);
        }
      }
    }, { threshold: 0.35 });
    for (var a = 0; a < arts.length; a++) io.observe(arts[a]);
  } else {
    for (var a2 = 0; a2 < arts.length; a2++) arts[a2].classList.add("in");
  }

  // ------------------------------------------------------------------
  // 3. Heartbeat stepper: follow the bit through one run.
  // ------------------------------------------------------------------
  var hb = document.getElementById("hb-svg");
  var player = document.getElementById("hb-player");
  var list = document.getElementById("hb-steps");
  if (!hb || !player || !list) return;

  var bit = document.getElementById("hb-bit");
  var status = document.getElementById("hb-status");
  var playBtn = document.getElementById("hb-play");
  var prevBtn = document.getElementById("hb-prev");
  var nextBtn = document.getElementById("hb-next");
  var routeBtns = player.querySelectorAll("[data-route]");
  var STEP_MS = 1500;
  var route = "s7a";
  var index = -1; // nothing highlighted until the reader starts
  var timer = null;

  function sequence() { return ["s1", "s2", "s3", "s4", "s5", "s6", route, "s8", "s9"]; }

  function renderSteps() {
    var active = document.querySelectorAll("#heartbeat .is-active");
    for (var i = 0; i < active.length; i++) active[i].classList.remove("is-active");
    var seq = sequence();
    prevBtn.disabled = index <= 0;
    nextBtn.disabled = index >= seq.length - 1;
    if (index < 0) { bit.setAttribute("hidden", ""); return; }

    var step = seq[index];
    var nodes = document.querySelectorAll('#heartbeat [data-step="' + step + '"]');
    for (var j = 0; j < nodes.length; j++) nodes[j].classList.add("is-active");
    var node = hb.querySelector('[data-step="' + step + '"]');
    bit.removeAttribute("hidden");
    bit.setAttribute("transform", "translate(" + node.getAttribute("data-x") + " " + node.getAttribute("data-y") + ")");
    var title = list.querySelector('[data-step="' + step + '"] h3');
    status.textContent = "step " + (index + 1) + "/" + seq.length + " · " + (title ? title.textContent.replace(/^\d+/, "").trim() : "");
  }

  function stop() {
    if (timer) window.clearInterval(timer);
    timer = null;
    playBtn.textContent = index >= sequence().length - 1 ? "Replay" : "Play";
  }
  function go(to) { index = Math.max(0, Math.min(sequence().length - 1, to)); renderSteps(); }
  function play() {
    if (index >= sequence().length - 1) index = -1;
    playBtn.textContent = "Pause";
    go(index + 1);
    timer = window.setInterval(function () {
      go(index + 1);
      if (index >= sequence().length - 1) stop();
    }, STEP_MS);
  }

  playBtn.addEventListener("click", function () { if (timer) stop(); else play(); });
  nextBtn.addEventListener("click", function () { stop(); go(index + 1); stop(); });
  prevBtn.addEventListener("click", function () { stop(); go(index - 1); stop(); });
  for (var rb = 0; rb < routeBtns.length; rb++) {
    routeBtns[rb].addEventListener("click", function () {
      route = this.getAttribute("data-route");
      for (var q = 0; q < routeBtns.length; q++) {
        routeBtns[q].setAttribute("aria-pressed", routeBtns[q] === this ? "true" : "false");
      }
      if (index >= 0) renderSteps();
    });
  }

  player.removeAttribute("hidden");
  renderSteps();
})();
