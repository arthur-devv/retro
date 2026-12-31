// Check that React rendered the shell after the Rust IPC handshake.
import { setTimeout as delay } from "node:timers/promises";

let last;
for (let attempt = 0; attempt < 60; attempt++) {
  let socket;
  try {
    const targets = await (await fetch("http://127.0.0.1:9222/json/list")).json();
    const page = targets.find((t) => t.type === "page" && t.title === "Rift");
    if (!page) throw Error("Waiting for the Rift WebView2 page");
    socket = new WebSocket(page.webSocketDebuggerUrl);
    const ready = await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(Error("WebView2 timeout")), 2000);
      socket.onopen = () => socket.send(JSON.stringify({
        id: 1, method: "Runtime.evaluate",
        params: { expression: `!!document.querySelector('#root input[placeholder="Search"]')` },
      }));
      socket.onerror = () => reject(Error("WebView2 connection failed"));
      socket.onmessage = ({ data }) => {
        const response = JSON.parse(data);
        if (response.id === 1) {
          clearTimeout(timer);
          resolve(response.result?.result.value);
        }
      };
    });
    if (ready) {
      console.log("WebView2 rendered the Rift search field");
      process.exit(0);
    }
    last = "Rift shell did not render";
  } catch (error) {
    last = error.message;
  } finally {
    socket?.close();
  }
  await delay(1000);
}
throw Error(last);
