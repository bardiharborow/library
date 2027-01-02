// Makes pages nicer that already work without it. Nothing here writes HTML from text: pages are
// fetched as documents, in which no script runs, and their parts are moved over.

/** Fetches one of the library's own pages. */
const load = (method, address, body) => new Promise((resolve, reject) => {
  const request = new XMLHttpRequest();
  request.open(method, address);
  request.responseType = "document";
  request.timeout = 30_000;
  request.setRequestHeader("Accept", "text/html");
  request.onload = () => {
    const main = request.response?.getElementById("main");
    main ? resolve({ page: request.response, main, status: request.status }) : reject(new Error("no page"));
  };
  request.onerror = request.ontimeout = () => reject(new Error("no answer"));
  request.send(body);
});

// Screen readers only notice changes in an element that was there before.
const status = document.createElement("p");
status.role = "status";
status.className = "hidden";
document.body.append(status);
const announce = (text) => { status.textContent = text.trim().replace(/\s+/g, " "); };

/** Shows another page's content here, without losing the place. */
const show = ({ page, main }) => {
  document.title = page.title;
  document.getElementById("main").replaceWith(document.adoptNode(main));
};

// Pages about something that is still going on follow it.
const facts = (region) => {
  const list = region.querySelector("[data-announce]");
  const terms = [...(list?.querySelectorAll("dt") ?? [])];
  return list ? terms.map((term) => `${term.textContent}: ${term.nextElementSibling.textContent}`) : [region.textContent];
};
/** Whether someone is working in this part, so that it must not change under their hands. */
const busy = (region) => region.contains(document.activeElement) ||
  [...region.querySelectorAll("input:not([type=hidden]), select, textarea")].some((field) =>
    field.type === "checkbox" || field.type === "radio" ? field.checked !== field.defaultChecked :
    "defaultValue" in field && field.value !== field.defaultValue);

const follow = async (pause) => {
  await new Promise((done) => setTimeout(done, pause));
  if (document.hidden) {
    await new Promise((done) => document.addEventListener("visibilitychange", done, { once: true }));
  }
  const region = document.getElementById("live");
  const address = region?.dataset.live;
  if (!address) return;
  try {
    const next = await load("GET", address);
    const fresh = next.page.getElementById("live");
    // Nobody is signed in any more, for example.
    if (!fresh) return;
    const main = document.getElementById("main");
    const title = main.querySelector("h1")?.textContent ?? "";
    const known = facts(region);
    const news = facts(fresh).filter((fact) => !known.includes(fact));
    if (!fresh.dataset.live && !busy(main)) {
      show(next);
    } else if (!busy(region)) {
      region.replaceWith(document.adoptNode(fresh));
    } else {
      // Try again later, and don't say the same twice.
      return follow(pause);
    }
    const heading = next.page.querySelector("h1")?.textContent ?? "";
    if (heading !== title) news.unshift(heading);
    if (news.length) announce(news.join(". "));
  } catch {
    // The link on the page still works.
  }
  return follow(Math.min(pause * 1.5, 15_000));
};
if (document.getElementById("live")?.dataset.live) follow(1000);

// Scanners type faster than pages load. Every code waits for its turn, and for the form's next key.
const waiting = [];
let sending = false;
const field = () => document.querySelector("form[data-scans] input.code");
const fail = (code) => {
  const input = field();
  input.value = [code, ...waiting.splice(0), input.value].filter(Boolean).join(", ");
  const message = document.createElement("p");
  message.className = "error";
  message.textContent = "The library didn’t take these codes. Check the connection and that you are still signed in, then press Enter.";
  input.closest("form").querySelector(".error")?.remove();
  input.closest(".inline").before(message);
  announce(message.textContent);
};
const send = async () => {
  sending = true;
  while (waiting.length) {
    const code = waiting.shift();
    const form = field().closest("form");
    const values = new URLSearchParams(new FormData(form, form.querySelector("button")));
    values.set(field().name, code);
    try {
      const next = await load("POST", form.getAttribute("action"), values);
      // Somebody was signed out, for example. What they scanned must not be lost.
      if (!next.page.querySelector("form[data-scans] input.code")) throw new Error("another page");
      const typed = field().value;
      const reason = form.elements.reason?.value;
      show(next);
      const input = field();
      input.value = typed;
      if (reason && input.form.elements.reason) input.form.elements.reason.value = reason;
      input.focus();
      announce(document.querySelector("#main .error, #main [role=status]")?.textContent ?? "");
    } catch {
      fail(code);
    }
  }
  sending = false;
};
document.addEventListener("submit", (event) => {
  const form = event.target;
  if (!form.matches("form[data-scans]")) return;
  const input = field();
  const scans = !event.submitter || event.submitter === form.querySelector("button");
  // While codes are on their way, the list isn't complete.
  if (!scans && !sending) return;
  event.preventDefault();
  if (scans && input.value.trim()) {
    waiting.push(...input.value.split(/[,;\n]/).map((code) => code.trim()).filter(Boolean));
    input.value = "";
    if (!sending) send();
  }
});

// The storage service explains problems with files in its own terms, so they are found here first.
document.addEventListener("submit", (event) => {
  const form = event.target;
  if (!form.matches("form[data-upload]")) return;
  const input = form.elements.file;
  const [file] = input.files;
  const { max, type, expires } = form.dataset;
  const extension = input.accept.split(",")[0];
  const problem =
    Date.now() / 1000 > Number(expires) ? "This form is too old. Load the page again." :
    !file ? "Choose a file." :
    file.size === 0 ? "This file is empty." :
    file.size > Number(max) ? "This file is too large." :
    file.type !== type && !file.name.toLowerCase().endsWith(extension) ? `This isn’t a file that ends in ${extension}.` : "";
  const message = document.getElementById("file-error");
  message.hidden = !problem;
  message.textContent = problem;
  input.toggleAttribute("aria-invalid", false);
  if (problem) {
    event.preventDefault();
    input.setAttribute("aria-invalid", "true");
    input.focus();
  } else {
    announce("The file is being sent.");
  }
});
