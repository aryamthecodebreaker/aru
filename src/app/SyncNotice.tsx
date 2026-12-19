import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { api, errText } from "../lib/api";
import { friendlyGoogleSignInError, friendlySyncError, needsSignIn } from "../lib/syncerror";
import { Notice, Spinner } from "../ui/controls";

/** One account's sync error, in plain words, with Sign in again when that fixes it. */
export function SyncNotice({ account, error, onSignedIn }: { account: string; error: string; onSignedIn?: () => void }) {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const signIn = needsSignIn(error) && account.includes("@");
  return (
    <Notice>
      {account ? `${account}: ` : ""}
      {err ?? friendlySyncError(error)}
      {signIn && (
        <>
          {" "}
          <button
            type="button"
            className="btn primary sm"
            disabled={busy}
            onClick={() => {
              setBusy(true);
              setErr(null);
              api
                .accountAdd(account)
                .then(() => onSignedIn?.())
                .catch((e) => setErr(friendlyGoogleSignInError(errText(e))))
                .finally(() => setBusy(false));
            }}
          >
            {busy ? <Spinner size={14} /> : <RefreshCw />} {busy ? "Finish in your browser…" : "Sign in again"}
          </button>
        </>
      )}
    </Notice>
  );
}
