import type { Failure } from './types';
export function guidance(code: string, remote: boolean) {
  switch (code) {
    case 'Unauthenticated': return { title:remote ? 'Your session needs replacing' : 'Your account needs attention', message:remote ? 'This device session expired or was revoked. Ask the administrator for a pairing invitation for your existing account.' : 'Ask the administrator to check your Linux account binding and community access.', action:remote ? 'settings' : 'retry', label:remote ? 'Recover account' : 'Check access again' };
    case 'CredentialStorage': return { title:'Unlock your Linux keyring', message:'Unlock the keyring for your desktop session, then retry. Your saved credential stays in the keyring.', action:'retry', label:'Retry after unlocking' };
    case 'AccessDenied': return { title:'Your access changed', message:'Private views and drafts were cleared. Reload to see what you can still access. Ask an administrator if access is missing.', action:'retry', label:'Reload available conversations' };
    case 'IdentityMismatch': return { title:'Community identity changed', message:'This address no longer matches the saved community or account. Ask the administrator to check it. Commons will keep the saved identity.', action:remote ? 'settings' : 'retry', label:remote ? 'View connection settings' : 'Check access again' };
    case 'TlsFailure': return { title:'Certificate could not be verified', message:'Ask the administrator to check the HTTPS certificate and address. Retry after they fix it.', action:remote ? 'settings' : 'retry', label:remote ? 'View connection settings' : 'Retry connection' };
    case 'ProtocolMismatch': return { title:'Community update required', message:'The desktop and community server do not support the same features. Ask the administrator which version to use.', action:remote ? 'settings' : 'retry', label:remote ? 'View connection settings' : 'Retry connection' };
    case 'ReplacementPending': return { title:'Pairing needs attention', message:'Open connection settings to resume or clear the interrupted pairing.', action:'settings', label:'Recover account' };
    case 'RateLimited': return { title:'Community is limiting requests', message:'Requests are paused until the retry time. Your current drafts are kept.', action:'retry', label:'Retry connection' };
    default: return { title:'Community is unavailable', message:'Check your network connection and whether the community service is running, then retry. Any pending send may already have been saved.', action:'retry', label:'Reconnect' };
  }
}
export function cooldownSeconds(failure: Failure): number {
  const seconds = failure.retry_after_seconds;
  return Number.isFinite(seconds) && seconds! >= 0 && seconds! <= 86400 ? Math.ceil(seconds!) : 60;
}
