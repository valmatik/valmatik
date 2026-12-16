// A decorative branching field, kept separate from the measured proof graphs.
const canvas = document.getElementById("filaments");
const ctx = canvas?.getContext("2d");
if (ctx) {
  const hero = canvas.parentElement,
    drop = document.getElementById("pg-drop"),
    toggle = document.getElementById("vm-motion");
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  let active = false,
    paused = reduced.matches,
    frame = 0,
    last = 0,
    time = 0;
  let w,
    h,
    cx,
    cy,
    radius,
    mx = 0,
    my = 0,
    u = 0,
    v = 0;
  let seed = 972;
  function rnd() {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  }
  const arms = [];
  for (let n = 0; n < 19; n++) {
    const angle = (n * 2 * Math.PI) / 19 + rnd() * 0.18,
      twist = 0.36 + rnd() * 0.64;
    for (let j = 0; j < 14; j++) {
      const fork = rnd() * 0.68,
        spread = (rnd() - 0.5) * 1.14;
      arms.push({
        angle,
        twist,
        fork,
        spread,
        length: 0.67 + rnd() * 1.27,
        depth: rnd(),
        phase: rnd(),
        offset: rnd() * 0.12,
        teal: Math.sin(angle + 0.32) + rnd() * 0.6 < 0.16,
      });
    }
  }
  // Precompute the halo once. Only the projected paths and pulses change.
  const halo = document.createElement("canvas");
  halo.width = halo.height = 64;
  const g = halo.getContext("2d"),
    gradient = g.createRadialGradient(32, 32, 0, 32, 32, 32);
  gradient.addColorStop(0, "#fff");
  gradient.addColorStop(0.09, "#cbeaff99");
  gradient.addColorStop(0.3, "#ab8fff30");
  gradient.addColorStop(1, "#9073ff00");
  g.fillStyle = gradient;
  g.fillRect(0, 0, 64, 64);
  function draw() {
    ctx.clearRect(0, 0, w, h);
    const light = document.documentElement.dataset.theme === "light";
    ctx.globalCompositeOperation = light ? "source-over" : "lighter";
    const pulse = strength;
    for (const arm of arms) {
      const { angle, twist, spread, fork, length, depth, phase, offset, teal } =
        arm;
      const drift = Math.sin(angle * 4 + time * 0.6) * 0.09;
      const pos = (phase + time * (0.085 + 0.05 * depth)) % 1;
      const color = light
        ? teal
          ? "#037887"
          : "#db6238"
        : teal
          ? "#37e2cf"
          : "#be69ff";
      let x, y;
      ctx.beginPath();
      for (let i = 0; i <= 32; i++) {
        const t = i / 32,
          k = t * length;
        const a =
          angle +
          offset +
          twist * (1 - Math.exp(-k * 1.6)) +
          drift * k +
          spread * Math.max(0, t - fork) ** 1.4 +
          Math.sin(t * 9 + angle * 7 + time) * 0.032;
        const z =
          (depth - 0.5) * 0.32 +
          Math.sin(angle * 3 + k * 2 + time * 0.38) * 0.14;
        const r = (radius * (0.74 + k * 1.5)) / (1 - z * 0.6);
        x = cx + Math.cos(a) * r * (1.26 + 0.32 * t) + u * z * radius;
        y = cy + Math.sin(a) * r + v * z * radius;
        ctx.lineTo(x, y);
        if (i === Math.floor(pos * 32)) {
          const size = 9 + depth * 23;
          ctx.globalAlpha = (0.44 + depth * 0.5) * Math.sin(pos * Math.PI);
          ctx.drawImage(halo, x - size / 2, y - size / 2, size, size);
          if (light) {
            ctx.fillStyle = color;
            ctx.fillRect(x - 1.2, y - 1.2, 2.4, 2.4);
          }
        }
      }
      ctx.globalAlpha = 0.18 + depth * 0.42 + pulse * 0.16;
      ctx.strokeStyle = color;
      ctx.lineWidth = 0.45 + depth * 0.89;
      ctx.stroke();
      ctx.globalAlpha = 0.64;
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.arc(x, y, 0.55 + depth * 1.2, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  }
  let strength = 0;
  function tick(now) {
    if (now - last >= 33) {
      time += Math.min(0.06, (now - last) / 1000);
      last = now;
      strength +=
        ((drop.classList.contains("vm-dragging") ? 1 : 0) - strength) * 0.08;
      u += (mx - u) * 0.09;
      v += (my - v) * 0.09;
      draw();
    }
    frame = requestAnimationFrame(tick);
  }
  function sync() {
    cancelAnimationFrame(frame);
    toggle.hidden = false;
    toggle.toggleAttribute("data-playing", !paused && !inspector.open);
    toggle.textContent = paused ? "Play motion" : "Pause motion";
    if (active && !paused && !document.hidden && !inspector.open)
      frame = requestAnimationFrame(tick);
  }
  function size() {
    const rect = hero.getBoundingClientRect(),
      button = drop.getBoundingClientRect();
    w = rect.width;
    h = rect.height;
    cx = button.left + button.width / 2 - rect.left;
    cy = button.top + button.height / 2 - rect.top;
    radius = button.height * 0.54;
    const d = Math.min(1.5, devicePixelRatio);
    canvas.width = w * d;
    canvas.height = h * d;
    ctx.setTransform(d, 0, 0, d, 0, 0);
    draw();
  }
  toggle.onclick = () => {
    paused = !paused;
    sync();
  };
  reduced.addEventListener("change", () => {
    paused = reduced.matches;
    sync();
  });
  const inspector = document.getElementById("pg-root");
  new MutationObserver(sync).observe(inspector, {
    attributes: true,
    attributeFilter: ["open"],
  });
  document.addEventListener("visibilitychange", sync);
  hero.addEventListener("pointermove", (e) => {
    mx = ((e.clientX - cx) / w) * 2;
    my = ((e.clientY - hero.getBoundingClientRect().top - cy) / h) * 2;
  });
  hero.addEventListener("pointerleave", () => {
    mx = my = 0;
  });
  new MutationObserver(draw).observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["data-theme"],
  });
  const observer = new ResizeObserver(size);
  observer.observe(hero);
  observer.observe(drop);
  new IntersectionObserver(([entry]) => {
    active = entry.isIntersecting;
    sync();
  }).observe(hero);
  size();
  sync();
}
