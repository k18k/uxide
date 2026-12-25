// For: UxidePhotos UxideCamera UxideFiles
uxide.pick = (accept, capture) => new Promise((done) => {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = accept;
  if (capture) input.setAttribute("capture", "environment");
  input.onchange = () => {
    const file = input.files[0];
    done(file && { url: URL.createObjectURL(file), name: file.name, mime: file.type, size: file.size });
  };
  input.oncancel = () => done(null);
  input.click();
});
