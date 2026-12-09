// Dictation overlay state handler. Called by the Rust side via eval:
// window.__diktatOverlay.set(state, text)
(function () {
  var LABELS = {
    recording: 'Aufnahme…',
    transcribing: 'Wird erkannt…',
    improving: 'Wird verbessert…'
  };
  var pending = null;
  function apply(state, text) {
    var pill = document.getElementById('pill');
    var label = document.getElementById('text');
    if (!pill || !label) { pending = [state, text]; return; }
    if (state === 'hidden') { pill.className = ''; return; }
    label.textContent = text || LABELS[state] || '';
    pill.className = 'show ' + state;
  }
  window.__diktatOverlay = { set: apply };
  document.addEventListener('DOMContentLoaded', function () {
    if (pending) { apply(pending[0], pending[1]); pending = null; }
  });
})();
