/**
 * What a request of this page carries to be answered: its token (the desktop shell, a test rig), or
 * its half of the session. The browser adds the other half, a cookie, by itself: alone, neither opens
 * a route (`docs/security.md`, « A page's session »).
 */
export function credential(held: { token?: string; proof?: string }): Record<string, string> {
  if (held.token) return { Authorization: `Bearer ${held.token}` };
  return held.proof ? { 'Wzdr-Proof': held.proof } : {};
}
