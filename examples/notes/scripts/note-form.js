// Disables the note form's button while it submits, so a double click posts once.
// Loaded by the NoteForm component; the form works without it.
for (const form of document.querySelectorAll("form[data-note-form]")) {
  form.addEventListener("submit", () => {
    const button = form.querySelector("button");
    if (button) button.disabled = true;
  });
}
