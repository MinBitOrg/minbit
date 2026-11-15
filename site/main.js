// SPDX-License-Identifier: AGPL-3.0-or-later
// Heartbeat stepper: progressive enhancement only.
// Without this script the diagram and the full step list are still on the page.
(function () {
  "use strict";

  var svg = document.getElementById("hb-svg");
  var player = document.getElementById("hb-player");
  var list = document.getElementById("hb-steps");
  if (!svg || !player || !list) return;

  var bit = document.getElementById("hb-bit");
  var status = document.getElementById("hb-status");
  var playBtn = document.getElementById("hb-play");
  var prevBtn = document.getElementById("hb-prev");
  var nextBtn = document.getElementById("hb-next");
  var routes = player.querySelectorAll('input[name="hb-route"]');

  var STEP_MS = 1800;
  var index = -1; // nothing highlighted until the reader starts
  var timer = null;

  function route() {
    for (var i = 0; i < routes.length; i++) if (routes[i].checked) return routes[i].value;
    return "s7a";
  }

  function sequence() {
    return ["s1", "s2", "s3", "s4", "s5", "s6", route(), "s8", "s9"];
  }

  function all(step) {
    return document.querySelectorAll('#heartbeat [data-step="' + step + '"]');
  }

  function render() {
    var active = document.querySelectorAll("#heartbeat .is-active");
    for (var i = 0; i < active.length; i++) active[i].classList.remove("is-active");

    var seq = sequence();
    prevBtn.disabled = index <= 0;
    nextBtn.disabled = index >= seq.length - 1;

    if (index < 0) {
      bit.setAttribute("hidden", "");
      return;
    }

    var step = seq[index];
    var nodes = all(step);
    for (var j = 0; j < nodes.length; j++) nodes[j].classList.add("is-active");

    var node = svg.querySelector('[data-step="' + step + '"]');
    bit.removeAttribute("hidden");
    bit.style.transform = "translate(" + node.getAttribute("data-x") + "px," + node.getAttribute("data-y") + "px)";
    bit.classList.toggle("is-human", step === "s7b");

    var item = list.querySelector('[data-step="' + step + '"] h3');
    status.textContent = "Step " + (index + 1) + " of " + seq.length + ": " + (item ? item.textContent.replace(/^\d+/, "").trim() : "");
  }

  function stop() {
    if (timer) window.clearInterval(timer);
    timer = null;
    playBtn.textContent = index >= sequence().length - 1 ? "Replay" : "Play";
    playBtn.setAttribute("aria-pressed", "false");
  }

  function go(to) {
    index = Math.max(0, Math.min(sequence().length - 1, to));
    render();
  }

  function play() {
    if (index >= sequence().length - 1) index = -1;
    playBtn.textContent = "Pause";
    playBtn.setAttribute("aria-pressed", "true");
    go(index + 1);
    timer = window.setInterval(function () {
      if (index >= sequence().length - 1) return stop();
      go(index + 1);
      if (index >= sequence().length - 1) stop();
    }, STEP_MS);
  }

  playBtn.addEventListener("click", function () { timer ? stop() : play(); });
  nextBtn.addEventListener("click", function () { stop(); go(index + 1); stop(); });
  prevBtn.addEventListener("click", function () { stop(); go(index - 1); stop(); });
  for (var r = 0; r < routes.length; r++) {
    routes[r].addEventListener("change", function () { if (index >= 0) render(); });
  }

  player.removeAttribute("hidden");
  render();
})();
