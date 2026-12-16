// Decorative validation field: Valid (Emerald/Mint) and Invalid (Violation Crimson) document clusters. Proof data lives in the separate explorer.
const canvas = document.querySelector("#filaments");
const ctx = canvas?.getContext("2d");
if (ctx) {
  const main = canvas.parentElement,
    hero = main.querySelector(".hero"),
    inspector = document.querySelector("#pg-root");
  const toggle = document.querySelector("#vm-motion"),
    picker = document.querySelector("#pg-drop");
  const media = matchMedia("(prefers-reduced-motion: reduce)");
  let w,
    h,
    dpr,
    offset,
    metrics,
    small,
    paused = media.matches,
    frame,
    previous = 0,
    t = 0,
    energy = 0,
    hover = 0;
  let px = -900,
    py = -900,
    tx = px,
    ty = py,
    near = 0,
    inside = false;
  let seed,
    paths = [],
    stars = [],
    junctions = [],
    wave;
  function random() {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  }
  const smooth = () => random() - 0.5;
  // Each arc is a bundle of cubic curves with shared terminal points.
  function bundle(a, b, bend, count, spread, tint, weight = 1, pure = false) {
    const dx = b.x - a.x,
      dy = b.y - a.y,
      l = Math.hypot(dx, dy) || 1;
    const nx = -dy / l,
      ny = dx / l;
    for (let i = 0; i < count; i++) {
      const s = smooth(),
        depth = random(),
        q = bend + s * spread;
      const f = 0.25 + smooth() * 0.35;
      const g = 0.73 + smooth() * 0.35;
      const k = q + spread * (0.32 * Math.sin(i * 0.28) + smooth() * 0.2);
      const j = bend * 0.6 + s * spread * 0.65 + smooth() * spread * 0.25;
      const cx = a.x + dx * f + nx * k,
        cy = a.y + dy * f + ny * k;
      const ex = a.x + dx * g + nx * j,
        ey = a.y + dy * g + ny * j;
      const hue = pure ? tint : (tint + (random() < 0.22 ? 1 : 0)) % 3;
      const offset = random(),
        phase = random() * 6.28;
      if (count > 5 && i % 3 === 2) continue;
      paths.push({
        a,
        b,
        cx,
        cy,
        ex,
        ey,
        min: Math.min(a.y, b.y, cy, ey),
        max: Math.max(a.y, b.y, cy, ey),
        tint: hue,
        depth,
        weight,
        seed: offset,
        phase,
      });
    }
  }
  function neuron(x, y, r, tint) {
    const node = { x, y, r, tint, phase: random() * 6.28 };
    junctions.push(node);
    // Dendrites share a trunk before dividing into smaller twigs, preserving the node's valid/invalid status.
    for (let i = 0; i < 7; i++) {
      const angle = random() * 6.283;
      const branch = (from, angle, l, level) => {
        const end = {
          x: from.x + Math.cos(angle) * l,
          y: from.y + Math.sin(angle) * l,
        };
        bundle(
          from,
          end,
          l * smooth() * 0.8,
          level * 2 + 1,
          l * 0.31,
          tint,
          0.66,
          true,
        );
        if (level > 0) {
          branch(end, angle + random() * 0.8, l * 0.68, level - 1);
          branch(end, angle - random() * 0.85, l * 0.6, level - 1);
        } else
          stars.push({ ...end, tint, r: random() * 1.4 + 0.4, phase: angle });
      };
      branch(node, angle, r * (0.26 + random() * 0.48), 1);
    }
    return node;
  }
  function layout() {
    seed = 237;
    paths = [];
    stars = [];
    junctions = [];
    const bounds = main.getBoundingClientRect();
    w = innerWidth;
    small = w <= 850;
    h = innerHeight;
    dpr = Math.min(
      devicePixelRatio,
      small ? 1.35 : 1.15,
      Math.sqrt(2350000 / (w * h)),
    );
    offset = bounds.top + scrollY;
    metrics =
      hero.querySelector(".metrics").getBoundingClientRect().top - bounds.top;
    const nextW = Math.round(w * dpr),
      nextH = Math.round(h * dpr);
    if (canvas.width !== nextW || canvas.height !== nextH) {
      canvas.width = nextW;
      canvas.height = nextH;
    }
    ctx.setTransform(canvas.width / w, 0, 0, canvas.height / h, 0, 0);
    const scale = Math.min(1.18, w / 1340);
    const axis = w / 2 + Math.min(w * 0.25, 385);
    const knot = (x, y, r, i) =>
      small
        ? neuron(
            w * (0.56 + x / 810),
            metrics - 145 + (y - 300) * 0.34,
            r * 0.51,
            i,
          )
        : neuron(axis + x * scale, (metrics * y) / 600, r * scale, i);
    const a = knot(166, 68, 96, 1),
      b = knot(-90, 183, 95, 0),
      c = knot(102, 301, 132, 2);
    const d = knot(-185, 409, 116, 1),
      e = knot(239, 483, 88, 0),
      f = knot(-24, 562, 72, 2);
    const arc = (a, b, bend, count, spread, tint) =>
      bundle(a, b, bend * scale, count, spread * scale, tint);
    arc(a, b, 164, 48, 179, 1);
    arc(b, c, -120, 70, 176, 0);
    arc(a, c, -191, 44, 242, 1);
    arc(b, d, 98, 30, 129, 0);
    arc(c, d, -132, 64, 196, 2);
    arc(d, f, 92, 37, 165, 1);
    arc(c, e, -128, 50, 190, 2);
    arc(c, f, 101, 26, 113, 0);
    arc(f, e, 94, 42, 114, 0);
    if (!small) {
      arc({ x: w * 0.62, y: -127 }, b, -89, 34, 123, 0);
      arc({ x: w + 104, y: 146 }, c, 79, 38, 140, 1);
      arc(a, { x: w + 100, y: -100 }, 80, 25, 170, 2);
    }
    const margin = Math.max(6, (w - 1170) * 0.27);
    let right = neuron(w - margin, metrics + 180, 65, 1),
      left = neuron(margin, metrics + 310, 64, 0);
    arc(e, right, -97, 26, 132, 1);
    arc(f, right, 172, 25, 132, 2);
    bundle(f, left, 158, 31, 144, 0, 0.57);
    for (let row = 0; row < Math.ceil((bounds.height - metrics) / 425); row++) {
      const y = metrics + 565 + row * 425;
      const a = neuron(
        margin * (0.4 + random() * 1.7),
        y + random() * 122,
        85,
        row % 3,
      );
      const b = neuron(
        w - margin * (0.4 + random() * 1.7),
        y + random() * 130,
        87,
        (row + 1) % 3,
      );
      bundle(left, a, (row % 2 ? 1 : -1) * 124, 22, 150, row % 3, 0.66);
      bundle(right, b, (row % 2 ? -1 : 1) * 140, 25, 190, (row + 1) % 3, 0.66);
      bundle(a, b, 385 * smooth(), 9, 244, (row + 2) % 3, 0.25);
      left = a;
      right = b;
    }
    for (let i = 0; i < 340; i++)
      stars.push({
        x: small ? w * random() : axis + smooth() * 800 * scale,
        y: small ? metrics - 260 + random() * 240 : random() * metrics,
        r: random() * 1.6,
        phase: random() * 6,
        tint: i % 3,
      });
    if (!document.documentElement.matches(".vm-intro-loading,.vm-intro-pending"))
      draw();
  }
  // Semantic document states: Valid (Emerald/Mint: tints 0 & 2) and Invalid (Violation Crimson: tint 1).
  const palette = [
    ["#10b981", "#e11d48", "#059669"],
    ["#00d58a", "#f43f5e", "#2dd4a8"],
  ];
  const sprites = new Map();
  function glow(x, y, size, color, alpha) {
    let sprite = sprites.get(color);
    if (!sprite) {
      sprite = document.createElement("canvas");
      sprite.width = sprite.height = 128;
      const s = sprite.getContext("2d");
      const g = s.createRadialGradient(64, 64, 0, 64, 64, 64);
      g.addColorStop(0, color);
      g.addColorStop(0.25, color + "63");
      g.addColorStop(1, color + "00");
      s.fillStyle = g;
      s.fillRect(0, 0, 128, 128);
      sprites.set(color, sprite);
    }
    ctx.globalAlpha = alpha;
    ctx.drawImage(sprite, x - size, y - size, size * 2, size * 2);
  }
  function point(x, y, r, color, alpha) {
    ctx.globalAlpha = alpha;
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.arc(x, y, r, 0, Math.PI * 2);
    ctx.fill();
  }
  function draw() {
    const top = scrollY - offset,
      bottom = top + h;
    const light = document.documentElement.dataset.theme === "light",
      colors = palette[light ? 0 : 1];
    ctx.clearRect(0, 0, w, h);
    ctx.save();
    ctx.translate(0, -top);
    ctx.globalCompositeOperation = light ? "source-over" : "lighter";
    const focusX = small ? w * 0.54 : w * 0.74,
      focusY = metrics - (small ? 140 : 295);
    const focus = energy + hover * 0.48;
    const mx = px,
      my = py + top;
    const nodes = new Map();
    function project(p) {
      if (nodes.has(p)) return nodes.get(p);
      const dist = Math.hypot(mx - p.x, my - p.y),
        push = near * Math.exp((-dist * dist) / 79400);
      const local = p.y < metrics + 60 ? focus : 0;
      const x = p.x + (mx - p.x) * push * 0.25 + (focusX - p.x) * local * 0.14;
      const y = p.y + (my - p.y) * push * 0.25 + (focusY - p.y) * local * 0.14;
      const val = { x, y, push };
      nodes.set(p, val);
      return val;
    }
    for (const path of paths) {
      if (path.max < top - 65 || path.min > bottom + 65) continue;
      const { a, b, cx, cy, ex, ey, depth, phase, seed, tint, weight } = path;
      const from = project(a),
        to = project(b);
      const dx = mx - (a.x + cx + ex + b.x) * 0.25,
        dy = my - (a.y + cy + ey + b.y) * 0.25;
      const heat = near * Math.exp(-(dx * dx + dy * dy) / 48000);
      const beat = wave
        ? Math.exp(
            -(
              ((Math.hypot(wave.x - a.x, wave.y - a.y) - (t - wave.t) * 480) /
                105) **
              2
            ),
          )
        : 0;
      const amp = 1 + heat + beat;
      const drift = (5 + depth * 14) * Math.sin(t * 0.59 + phase) * amp;
      const c1 = cx + drift + dx * heat * 0.42,
        c2 = cy + drift * 0.6 + dy * heat * 0.42;
      const c3 = ex - drift * 0.69 + dx * heat * 0.28,
        c4 = ey + drift + dy * heat * 0.28;
      const color = colors[tint];
      ctx.globalAlpha = Math.min(
        0.94,
        weight *
          (0.12 + 0.3 * depth + 0.33 * heat + 0.13 * focus + 0.32 * beat),
      );
      ctx.lineWidth = 0.39 + 0.88 * depth + heat * 0.64;
      ctx.strokeStyle = color;
      ctx.beginPath();
      ctx.moveTo(from.x, from.y);
      ctx.bezierCurveTo(c1, c2, c3, c4, to.x, to.y);
      ctx.stroke();
      if (seed < 0.41) {
        const k = (seed * 2.4 + t * (0.058 + 0.064 * depth)) % 1,
          m = 1 - k;
        const x =
          m * m * m * from.x +
          3 * m * m * k * c1 +
          3 * m * k * k * c3 +
          k * k * k * to.x;
        const y =
          m * m * m * from.y +
          3 * m * m * k * c2 +
          3 * m * k * k * c4 +
          k * k * k * to.y;
        if (y < top || y > bottom) continue;
        const power = Math.sin(k * Math.PI);
        point(
          x,
          y,
          (0.6 + depth * 1.15) * amp,
          light ? color : "#f8fafc",
          power * 0.81,
        );
        if (depth > 0.47) glow(x, y, 7 * amp, color, power * 0.58);
      }
    }
    for (const p of stars) {
      if (p.y < top - 20 || p.y > bottom + 20) continue;
      const { x, y, push } = project(p);
      point(
        x,
        y,
        p.r * (1 + push),
        colors[p.tint],
        0.52 + 0.31 * Math.cos(t + p.phase),
      );
    }
    for (const p of junctions) {
      if (p.y < top - 120 || p.y > bottom + 120) continue;
      const { x, y, push } = project(p),
        r = (1 + push * 0.9 + 0.11 * Math.cos(t + p.phase)) * p.r;
      glow(x, y, r * 0.77, colors[p.tint], light ? 0.33 : 0.46);
      glow(x, y, r * 0.27, colors[p.tint], 0.86);
      point(x, y, 3 + push * 3, "#ffffff", 1);
    }
    if (near > 0.03) glow(mx, my, 120, colors[0], near * (light ? 0.16 : 0.26));
    if (energy > 0.02)
      glow(focusX, focusY, small ? 150 : 365, colors[0], energy * 0.48);
    // Keep paragraphs clear of bright nodes at narrow viewport widths.
    if (w < 1240) {
      const fade = ctx.createLinearGradient(0, metrics + 60, 0, metrics + 220);
      fade.addColorStop(0, "transparent");
      fade.addColorStop(1, small ? "#000d" : "#0008");
      ctx.globalCompositeOperation = "destination-out";
      ctx.fillStyle = fade;
      ctx.globalAlpha = 1;
      ctx.fillRect(0, metrics + 60, w, Math.max(0, bottom - metrics));
    }
    ctx.restore();
  }
  let lastInput = -1000;
  function tick(now) {
    const interacting = now - lastInput < 550;
    const interval = interacting ? 15 : scrollY > metrics ? 78 : 40;
    if (now - previous >= interval) {
      t += Math.min(0.1, (now - previous) / 1000);
      previous = now;
      if (wave && t - wave.t > 3) wave = null;
      px += (tx - px) * 0.21;
      py += (ty - py) * 0.21;
      near += ((inside ? 1 : 0) - near) * 0.17;
      energy +=
        ((hero.classList.contains("vm-dragging") ? 1 : 0) - energy) * 0.085;
      hover +=
        ((picker.matches(":hover,:focus-visible") ? 1 : 0) - hover) * 0.13;
      draw();
    }
    frame = requestAnimationFrame(tick);
  }
  function sync() {
    cancelAnimationFrame(frame);
    toggle.hidden = false;
    toggle.textContent = paused ? "Play motion" : "Pause motion";
    const playing =
      !paused &&
      !document.hidden &&
      !inspector.open &&
      !document.documentElement.matches(
        ".vm-intro-loading,.vm-intro-pending",
      ) &&
      document.querySelector("#valmatik-launch-video")?.paused !== false;
    toggle.toggleAttribute("data-playing", playing);
    if (playing) frame = requestAnimationFrame(tick);
  }
  toggle.onclick = () => {
    paused = !paused;
    sync();
  };
  media.addEventListener("change", () => {
    paused = media.matches;
    sync();
  });
  function follow(e) {
    lastInput = performance.now();
    if (!inside) {
      px = e.clientX;
      py = e.clientY;
    }
    inside = true;
    tx = e.clientX;
    ty = e.clientY;
  }
  main.addEventListener("pointermove", follow, { passive: true });
  main.addEventListener("dragover", follow);
  main.addEventListener("pointerleave", () => {
    inside = false;
  });
  main.addEventListener("pointerdown", (e) => {
    if (!paused) wave = { x: e.clientX, y: e.clientY + scrollY - offset, t };
  });
  document.addEventListener("visibilitychange", sync);
  new MutationObserver(sync).observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["class"],
  });
  const movie = document.querySelector("#valmatik-launch-video");
  movie?.addEventListener("play", sync);
  movie?.addEventListener("pause", sync);
  new MutationObserver(sync).observe(inspector, {
    attributes: true,
    attributeFilter: ["open"],
  });
  new MutationObserver(draw).observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["data-theme"],
  });
  let resizeFrame = 0;
  const scheduleLayout = () => {
    if (resizeFrame) return;
    resizeFrame = requestAnimationFrame(() => {
      resizeFrame = 0;
      layout();
    });
  };
  let scrollFrame = 0;
  const scheduleScrollDraw = () => {
    if (scrollFrame) return;
    scrollFrame = requestAnimationFrame(() => {
      scrollFrame = 0;
      draw();
    });
  };
  const resize = new ResizeObserver(scheduleLayout);
  resize.observe(main);
  resize.observe(hero);
  window.addEventListener("resize", scheduleLayout);
  window.addEventListener(
    "scroll",
    () => {
      lastInput = performance.now();
      if (paused || movie?.paused === false) scheduleScrollDraw();
    },
    { passive: true },
  );
  layout();
  sync();
}
