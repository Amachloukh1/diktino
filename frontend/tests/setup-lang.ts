// The tests check the German source texts of the interface.
process.env.DIKTINO_UI_LANG = 'de';
if (typeof window !== 'undefined') {
  try {
    window.localStorage.setItem('ui-language', 'de');
  } catch {
    /* no storage */
  }
}
