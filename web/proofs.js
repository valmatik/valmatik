const $ = (id) => document.getElementById(id);
const name =
  new URLSearchParams(location.search).get("graph") === "kani"
    ? "kani"
    : "lean";
const kani = name === "kani";
document.body.className = name;
$(name).setAttribute("aria-current", "page");
const canvas = document.querySelector("canvas"),
  ctx = canvas.getContext("2d");
const image = new Image();
image.src = $(name).dataset.image;
async function start() {
  const [{ nodes, links, roots }] = await Promise.all([
    fetch($(name).dataset.graph).then((r) => r.json()),
    image.decode(),
  ]);
  const incoming = nodes.map(() => []),
    outgoing = nodes.map(() => []);
  for (const [a, b] of links) {
    outgoing[a].push(b);
    incoming[b].push(a);
  }
  $("scope").textContent = kani
    ? "Five bounded Rust harnesses connect to 554 properties and their categories. 549 passed, 5 were unreachable (0 in ValMatik crates; all 5 are inside Rust core/alloc internals), and none failed."
    : "Three Lean 4 proofs cover unconditional round_scaled_error (clamped at min(scale, 18)), rounding_error (scale <= 18), and add_units_exact directly on extracted Rust kernels with no caller-checked (q, r, half) preconditions. Follow 86,367 references across 5,714 declarations, including libraries, to depth ten.";
  const color = kani ? "#68f5e0" : "#efa6ff";
  let w,
    h,
    scale,
    x,
    y,
    base,
    selected = -1,
    hover = -1;
  function fit() {
    w = canvas.clientWidth;
    h = canvas.clientHeight;
    const d = Math.min(2, devicePixelRatio);
    canvas.width = w * d;
    canvas.height = h * d;
    ctx.setTransform(d, 0, 0, d, 0, 0);
    base = scale = Math.min(w / 1080, h / 980);
    x = w / 2 - 540 * scale;
    y = h / 2 - 600 * scale;
    draw();
  }
  function dot(id, r, fill) {
    const [, u, v] = nodes[id];
    ctx.fillStyle = fill;
    ctx.beginPath();
    ctx.arc(u, v, r / scale, 0, Math.PI * 2);
    ctx.fill();
  }
  function draw() {
    ctx.clearRect(0, 0, w, h);
    ctx.save();
    ctx.translate(x, y);
    ctx.scale(scale, scale);
    ctx.globalAlpha = selected < 0 ? 1 : 0.38;
    ctx.drawImage(image, 0, 240, 2160, 1940, 0, 120, 1080, 970);
    ctx.globalAlpha = 1;
    if (scale > base * 1.6)
      for (let i = 0; i < nodes.length; i++) dot(i, 1.7, "#edd8ffb0");
    if (selected >= 0) {
      const [, u, v] = nodes[selected];
      for (const [list, c] of [
        [outgoing[selected], color],
        [incoming[selected], "#f8d680"],
      ]) {
        ctx.strokeStyle = c;
        ctx.lineWidth = 1.4 / scale;
        ctx.globalAlpha = list.length > 100 ? 0.32 : 0.84;
        for (const id of list) {
          const [, a, b] = nodes[id];
          ctx.beginPath();
          ctx.moveTo(u, v);
          ctx.bezierCurveTo(u, v + (b - v) * 0.4, a, v + (b - v) * 0.6, a, b);
          ctx.stroke();
          dot(id, 3, c);
        }
      }
      ctx.globalAlpha = 1;
      dot(selected, 10, color);
      dot(selected, 6, "#080911");
      dot(selected, 3, "white");
    }
    for (const id of roots)
      if (id !== selected) {
        dot(id, 6, color);
        dot(id, 3, "white");
      }
    if (hover >= 0) dot(hover, 5, "white");
    ctx.restore();
  }
  function zoom(f, a = w / 2, b = h / 2) {
    const next = Math.max(base * 0.8, Math.min(base * 24, scale * f));
    x = a + ((x - a) * next) / scale;
    y = b + ((y - b) * next) / scale;
    scale = next;
    draw();
  }
  function button(i) {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = nodes[i][0];
    b.onclick = (e) => {
      select(i, !roots.includes(i));
      if (roots.includes(i)) fit();
      if (!e.detail) $("selected").focus();
    };
    return b;
  }
  function list(container, label, ids) {
    const title = document.createElement("h3");
    title.textContent = label + " (" + ids.length + ")";
    container.append(title);
    const box = document.createElement("div");
    box.className = "links";
    container.append(box);
    let start = 0;
    function more() {
      const end = Math.min(ids.length, start + 50);
      for (; start < end; start++) box.append(button(ids[start]));
      if (start < ids.length) {
        const next = document.createElement("button");
        next.textContent = "Show more";
        next.onclick = () => {
          const index = start;
          next.remove();
          more();
          box.children[index].focus();
        };
        box.append(next);
      }
    }
    more();
  }
  function select(i, center = true) {
    selected = i;
    hover = -1;
    $("hint").textContent = "";
    $("selected").textContent = nodes[i][0];
    $("neighbors").replaceChildren();
    $("results").replaceChildren();
    $("lookup").value = "";
    for (const [j, b] of [...$("roots").children].entries())
      b.setAttribute("aria-pressed", roots[j] === i);
    list($("neighbors"), kani ? "Links to" : "Uses", outgoing[i]);
    list($("neighbors"), kani ? "Linked from" : "Used by", incoming[i]);
    if (center) {
      scale = Math.max(scale, base * 1.6);
      x = w / 2 - nodes[i][1] * scale;
      y = h / 2 - nodes[i][2] * scale;
    }
    draw();
  }
  for (const id of roots) $("roots").append(button(id));
  $("lookup").disabled = false;
  $("lookup").oninput = (e) => {
    $("results").replaceChildren();
    const q = e.target.value.toLowerCase().trim();
    if (q)
      list(
        $("results"),
        "Matches",
        nodes.flatMap(([n], i) => (n.toLowerCase().includes(q) ? [i] : []))
          .sort((a,b) => nodes[a][0].length - nodes[b][0].length),
      );
  };
  $("lookup").onkeydown = (e) => {
    if (e.key === "Enter") $("results").querySelector("button")?.click();
  };
  $("plus").onclick = () => zoom(1.5);
  $("minus").onclick = () => zoom(1 / 1.5);
  $("fit").onclick = () => {
    selected = -1;
    $("selected").textContent = "";
    $("neighbors").replaceChildren();
    for (const b of $("roots").children)
      b.setAttribute("aria-pressed", "false");
    fit();
  };
  canvas.onwheel = (e) => {
    e.preventDefault();
    zoom(Math.exp(-e.deltaY * 0.0015), e.offsetX, e.offsetY);
  };
  canvas.onkeydown = (e) => {
    const move = {
      ArrowUp: [0, 40],
      ArrowDown: [0, -40],
      ArrowRight: [-40, 0],
      ArrowLeft: [40, 0],
    }[e.key];
    if (move) {
      e.preventDefault();
      x += move[0];
      y += move[1];
      draw();
    }
    if (e.key === "+" || e.key === "=") zoom(1.5);
    if (e.key === "-") zoom(1 / 1.5);
    if (e.key === "Home") fit();
  };
  function nearest(a, b) {
    let min = 15,
      found = -1;
    nodes.forEach(([, u, v], i) => {
      const d = Math.hypot(a - x - u * scale, b - y - v * scale);
      if (d < min) {
        min = d;
        found = i;
      }
    });
    return found;
  }
  const touches = new Map();
  let moved = 0;
  canvas.onpointerdown = (e) => {
    canvas.setPointerCapture(e.pointerId);
    touches.set(e.pointerId, [e.offsetX, e.offsetY]);
    moved = touches.size === 1 ? 0 : 10;
  };
  canvas.onpointermove = (e) => {
    const a = e.offsetX,
      b = e.offsetY,
      prev = touches.get(e.pointerId);
    if (!prev) {
      const i = nearest(a, b);
      if (i !== hover) {
        hover = i;
        $("hint").textContent = i < 0 ? "" : nodes[i][0];
        draw();
      }
      return;
    }
    const [u, v] = prev;
    moved += Math.hypot(a - u, b - v);
    touches.set(e.pointerId, [a, b]);
    if (touches.size === 2) {
      const [c, d] = [...touches].find(([key]) => key !== e.pointerId)[1];
      zoom(
        Math.hypot(a - c, b - d) / Math.max(1, Math.hypot(u - c, v - d)),
        c,
        d,
      );
    } else {
      x += a - u;
      y += b - v;
      draw();
    }
  };
  canvas.onpointerup = (e) => {
    touches.delete(e.pointerId);
    if (moved < 6) {
      const i = nearest(e.offsetX, e.offsetY);
      if (i >= 0) select(i, false);
    }
  };
  canvas.onpointercancel = (e) => touches.delete(e.pointerId);
  canvas.onpointerleave = () => {
    hover = -1;
    $("hint").textContent = "";
    draw();
  };
  new ResizeObserver(fit).observe(canvas);
  fit();
}
start().catch(() => {
  $("scope").textContent =
    "Graph unavailable. Reload or open the CI run to inspect the checks.";
});
