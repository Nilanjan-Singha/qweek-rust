/**
 * Offline desktop mode: Supabase client is disabled in qweek-rust
 * so the app boots instantaneously with zero network calls.
 */
export function getSupabaseBrowserClient(): null {
  return null;
}
