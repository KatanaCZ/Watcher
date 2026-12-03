window.ipc = {
  postMessage(m) {
    window.__ipcLog = (window.__ipcLog || []).concat(m);
    console.log('ipc', m);
  },
};