// For: UxideRecorder
uxide.modules.UxideRecorder = {
  async start() {
    if (this.running || this.isAsking) throw new Error("A recording is running already");
    if (!navigator.mediaDevices || !globalThis.MediaRecorder) throw new Error("This page cannot use the microphone");
    let stream;
    this.isAsking = true;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch (error) {
      throw new Error(error.name === "NotAllowedError" ? "The app may not use the microphone" : `The microphone does not answer: ${error.message}`);
    } finally {
      this.isAsking = false;
    }
    const recorder = new MediaRecorder(stream);
    const parts = [];
    recorder.ondataavailable = ({ data }) => parts.push(data);
    recorder.start();
    this.running = { recorder, stream, parts };
  },

  stop({ keep }) {
    const { recorder, stream, parts } = this.running ?? {};
    if (!recorder) throw new Error("Nothing is being recorded");
    this.running = null;
    return new Promise((done) => {
      recorder.onstop = () => {
        stream.getTracks().forEach((track) => track.stop());
        if (!keep) return done(null);
        const mime = (recorder.mimeType || "audio/webm").split(";")[0];
        const file = new Blob(parts, { type: mime });
        done({ url: URL.createObjectURL(file), name: `recording.${mime.split("/")[1]}`, mime, size: file.size });
      };
      recorder.stop();
    });
  },
};
