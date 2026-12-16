const form = document.querySelector("form[data-contact-handler]");
if (form) {
  const button = form.querySelector("button");
  const status = form.querySelector("[role=status]");
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (button.disabled) return;
    button.disabled = true;
    status.textContent = "Sending…";
    try {
      const res = await fetch("/api/contact", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(Object.fromEntries(new FormData(form))),
      });
      if (res.ok && (await res.json()).ok) {
        status.textContent = "Message sent. Thank you!";
        form.reset();
      } else {
        status.textContent =
          res.status === 429
            ? "Too many attempts. Please try again later."
            : "Could not send. Check the fields and try again.";
      }
    } catch {
      status.textContent = "Could not send. Please try again later.";
    } finally {
      button.disabled = false;
    }
  });
  button.disabled = false;
}
