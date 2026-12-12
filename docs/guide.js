const contents = document.querySelector("#contents");
const toggle = document.querySelector(".contents-toggle");
const search = contents.querySelector("input");
const results = document.querySelector("#results");
const topics = Array.from(document.querySelectorAll("#topics a"), link => {
  const section = document.querySelector(link.hash);
  return { link, section, text: section.textContent.replace(/\s+/g, " ").trim() };
});

function setContentsOpen(open) {
  toggle.setAttribute("aria-expanded", open);
  if (open) contents.scrollTop = 0;
}

toggle.addEventListener("click", () => {
  setContentsOpen(toggle.getAttribute("aria-expanded") !== "true");
});
document.addEventListener("click", event => {
  if (!event.target.closest("aside") || event.target.closest("a")) setContentsOpen(false);
});
document.addEventListener("keydown", event => {
  if (event.key === "/" && event.target !== search && !event.ctrlKey && !event.metaKey && !event.altKey) {
    event.preventDefault();
    setContentsOpen(true);
    search.focus();
    search.select();
  }
  if (event.key === "Escape" && toggle.offsetWidth && toggle.getAttribute("aria-expanded") === "true") {
    setContentsOpen(false);
    toggle.focus();
  }
});

search.addEventListener("input", () => {
  const query = search.value.toLowerCase().trim();
  const words = query.split(/\s+/);
  let count = 0;
  for (const { link, text } of topics) {
    link.querySelector("small")?.remove();
    const lower = text.toLowerCase();
    link.hidden = !words.every(word => lower.includes(word));
    if (link.hidden) continue;
    count++;
    if (!query || link.textContent.toLowerCase().includes(query)) continue;

    const first = lower.indexOf(query);
    const index = first >= 0 ? first : lower.indexOf(words[0]);
    const start = index > 35 ? text.lastIndexOf(" ", index - 25) + 1 : 0;
    const end = text.indexOf(" ", index + Math.max(query.length, 45));
    const snippet = document.createElement("small");
    snippet.textContent = (start ? "…" : "") + text.slice(start, end < 0 ? undefined : end) + (end < 0 ? "" : "…");
    link.append(snippet);
  }
  for (const group of contents.querySelectorAll("#topics > div")) {
    group.hidden = !group.querySelector("a:not([hidden])");
  }
  results.textContent = !query ? "" : count === 0 ? "No topics found. Try a shorter search." :
    count + (count === 1 ? " matching topic" : " matching topics");
});
search.addEventListener("keydown", event => {
  if (event.key === "Enter") contents.querySelector("a:not([hidden])")?.click();
});

function trackSection() {
  const active = topics.findLast(({ section }) => section.getBoundingClientRect().top <= 130) || topics[0];
  if (active.link.hasAttribute("aria-current")) return;
  contents.querySelector("[aria-current]")?.removeAttribute("aria-current");
  active.link.setAttribute("aria-current", "location");
}

document.addEventListener("scroll", trackSection, { passive: true });
trackSection();
