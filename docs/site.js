const root = document.documentElement;
root.classList.add("js");
try {
  root.classList.toggle("dark", localStorage.getItem("twome-theme") === "dark");
} catch {
  // A local file may have no access to storage.
}

document.addEventListener("DOMContentLoaded", () => {
  const theme = document.querySelector(".theme");
  theme.setAttribute("aria-pressed", root.classList.contains("dark"));
  theme.addEventListener("click", () => {
    const dark = root.classList.toggle("dark");
    theme.setAttribute("aria-pressed", dark);
    try {
      localStorage.setItem("twome-theme", dark ? "dark" : "light");
    } catch {
      // The selected theme still works on this page.
    }
  });

  const menu = document.querySelector(".menu");
  const navigation = document.querySelector("#main-nav");
  function toggleMenu(open) {
    menu.setAttribute("aria-expanded", open);
    navigation.classList.toggle("open", open);
  }
  menu.addEventListener("click", event => {
    const open = !navigation.classList.contains("open");
    toggleMenu(open);
    if (open && event.detail === 0) navigation.querySelector("a").focus();
  });
  navigation.addEventListener("focusout", event => {
    if (event.relatedTarget && !navigation.contains(event.relatedTarget)) toggleMenu(false);
  });
  document.addEventListener("click", event => {
    if (!menu.contains(event.target)) toggleMenu(false);
  });
  document.addEventListener("keydown", event => {
    if (event.key === "Escape" && navigation.classList.contains("open")) {
      toggleMenu(false);
      menu.focus();
    }
  });

  document.querySelectorAll("pre").forEach(addCopyButton);
  if (document.querySelector(".tour")) setupTour();
});

function addCopyButton(block) {
  const code = block.querySelector("code");
  const button = document.createElement("button");
  button.type = "button";
  button.className = "copy";
  button.textContent = "Copy";
  button.setAttribute("aria-live", "polite");
  block.append(button);
  let reset;
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = "Copied";
    } catch {
      const selection = window.getSelection();
      selection.selectAllChildren(code);
      button.textContent = document.execCommand("copy") ? "Copied" : "Ctrl+C";
    }
    clearTimeout(reset);
    reset = setTimeout(() => { button.textContent = "Copy"; }, 2000);
  });
}

function setupTour() {
  const screen = document.querySelector(".screen");
  const image = screen.querySelector("img");
  const views = document.querySelectorAll("[data-view]");
  const descriptions = document.querySelectorAll(".captions > div");
  const mainAlt = image.alt;

  function select(view) {
    for (const button of views) button.setAttribute("aria-pressed", view === button.dataset.view);
    for (const content of descriptions) content.hidden = content.id !== view;
    image.alt = document.getElementById(view).dataset.alt || mainAlt;
    image.src = "assets/" + view + ".webp";
  }

  select("writing");
  for (const button of views) {
    button.addEventListener("click", () => select(button.dataset.view));
  }

  const modal = document.querySelector("dialog");
  const zoom = modal.querySelector(".zoom");
  const large = zoom.querySelector("img");
  screen.addEventListener("click", () => {
    large.src = image.src;
    large.alt = image.alt;
    zoom.classList.remove("large");
    modal.showModal();
  });
  modal.addEventListener("click", event => {
    if (event.target === modal) modal.close();
  });
  const zoomButton = zoom.querySelector("button");
  zoomButton.addEventListener("click", event => {
    const x = event.detail ? event.offsetX / large.width : .5;
    const y = event.detail ? event.offsetY / large.height : .5;
    if (zoom.classList.toggle("large")) {
      zoom.scrollLeft = large.width * x - zoom.clientWidth / 2;
      zoom.scrollTop = large.height * y - zoom.clientHeight / 2;
    }
    zoomButton.setAttribute("aria-pressed", zoom.classList.contains("large"));
  });
  modal.addEventListener("close", () => zoomButton.setAttribute("aria-pressed", "false"));
}
