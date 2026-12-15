export const config = {
  path: "/api/contact",
  rateLimit: {
    action: "rate_limit",
    aggregateBy: ["ip", "domain"],
    windowSize: 60,
    windowLimit: 5,
  },
};
const reply = (status) =>
  Response.json(
    { ok: status === 200 },
    {
      status,
      headers: { "Cache-Control": "no-store", "X-Robots-Tag": "noindex" },
    },
  );
export default async function contact(req) {
  if (req.method !== "POST") return reply(405);
  if (
    ![
      "https://valmatik.com",
      "https://www.valmatik.com",
      "https://valmatik.netlify.app",
    ].includes(req.headers.get("origin"))
  )
    return reply(403);
  if (req.headers.get("content-type")?.split(";")[0] !== "application/json")
    return reply(415);
  if (+req.headers.get("content-length") > 16384) return reply(413);
  const body = await req.text();
  if (Buffer.byteLength(body) > 16384) return reply(413);
  let data;
  try {
    data = JSON.parse(body);
  } catch {
    return reply(400);
  }
  if (
    !data ||
    data.website ||
    !["name", "email", "message"].every((k) => typeof data[k] === "string")
  )
    return reply(400);
  const [name, email, message] = [data.name, data.email, data.message].map(
    (v) => v.trim(),
  );
  if (
    !name ||
    name.length > 100 ||
    /[\x00-\x1f]/.test(name) ||
    email.length > 254 ||
    !/^[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}$/i.test(email) ||
    !message ||
    message.length > 3000
  )
    return reply(400);
  const key = Netlify.env.get("RESEND_API_KEY"),
    to = Netlify.env.get("CONTACT_TO");
  if (!key || !to) return reply(503);
  try {
    const res = await fetch("https://api.resend.com/emails", {
      method: "POST",
      headers: {
        Authorization: "Bearer " + key,
        "Content-Type": "application/json",
      },
      body: JSON.stringify({
        from: "ValMatik Website <website@valmatik.com>",
        to: [to],
        reply_to: email,
        subject: "ValMatik website inquiry",
        text: name + " <" + email + ">\n\n" + message,
      }),
      signal: AbortSignal.timeout(8000),
    });
    return reply(res.ok ? 200 : 502);
  } catch {
    return reply(502);
  }
}
