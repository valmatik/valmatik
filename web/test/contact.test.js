import test from "node:test";
import assert from "node:assert/strict";
import contact from "../netlify/functions/contact.mjs";
test("contact rejects malformed input and sends only to a fixed recipient", async (t) => {
  globalThis.Netlify = {
    env: { get: (k) => (k === "CONTACT_TO" ? "private@example.org" : "fake") },
  };
  const send = t.mock.method(globalThis, "fetch", async () =>
    Response.json({ id: "test" }),
  );
  const submit = (data, origin = "https://valmatik.com") =>
    contact(
      new Request("https://valmatik.com/api/contact", {
        method: "POST",
        headers: { origin, "Content-Type": "application/json" },
        body: JSON.stringify(data),
      }),
    );
  const valid = {
    name: "Test",
    email: "test@example.com",
    message: "Test",
    to: "other@example.net",
  };
  for (const patch of [
    { website: "bot" },
    { email: "a@b.c\ncc: sp@example.org" },
    { message: " " },
    { name: 42 },
  ])
    assert.equal((await submit({ ...valid, ...patch })).status, 400);
  assert.equal((await submit(valid, "https://other.example")).status, 403);
  assert.equal(send.mock.callCount(), 0);
  assert.equal((await submit(valid)).status, 200);
  const mail = JSON.parse(send.mock.calls[0].arguments[1].body);
  assert.deepEqual(mail.to, ["private@example.org"]);
  assert.equal(mail.reply_to, valid.email);
  delete globalThis.Netlify;
});
