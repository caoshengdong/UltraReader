const button = document.querySelector(".copy");
if (button && navigator.clipboard) {
  const name = button.textContent;
  button.hidden = false;
  button.addEventListener("click", async () => {
    await navigator.clipboard.writeText(button.nextElementSibling.textContent);
    button.textContent = button.dataset.done;
    setTimeout(() => { button.textContent = name; }, 1600);
  });
}
const tongues = document.querySelector(".tongues");
addEventListener("click", event => { if (!tongues.contains(event.target)) tongues.open = false; });
addEventListener("keydown", event => { if (event.key === "Escape") tongues.open = false; });
