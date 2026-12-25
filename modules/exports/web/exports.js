// For: UxideExports
uxide.modules.UxideExports = {
  file({ name, mime, data }) {
    return new File([Uint8Array.from(atob(data), (letter) => letter.charCodeAt(0))], name, { type: mime });
  },
  download(file) {
    const link = document.createElement("a");
    link.href = URL.createObjectURL(file);
    link.download = file.name;
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
  },
  async fileAt({ url, name, mime }) {
    const contents = await (await fetch(url)).blob();
    return new File([contents], name, { type: mime });
  },
  share(wanted) { return this.hand(this.file(wanted)); },
  async shareFile(wanted) { return this.hand(await this.fileAt(wanted)); },
  async saveFile(wanted) {
    this.download(await this.fileAt(wanted));
    return true;
  },
  async hand(file) {
    if (!navigator.canShare?.({ files: [file] })) return this.download(file);
    // Closing the share dialog is not a mistake.
    await navigator.share({ files: [file] }).catch((error) => {
      if (error.name !== "AbortError") throw error;
    });
  },
  save(wanted) {
    this.download(this.file(wanted));
    return true;
  },
};
