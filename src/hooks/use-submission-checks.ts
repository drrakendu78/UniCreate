import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useAuthSessionStore } from "@/stores/auth-session-store";
import { useManifestStore } from "@/stores/manifest-store";
import { useSettingsStore } from "@/stores/settings-store";
import type { Confirmations, ManifestValidation, OpenPullRequest } from "@/lib/types";

/** null while the check runs. */
type Check<T> = { value: T; error?: undefined } | { value?: undefined; error: unknown } | null;

function settle<T>(check: Promise<T>, set: (result: Check<T>) => void): () => void {
  let cancelled = false;
  set(null);
  check
    .then((value) => { if (!cancelled) set({ value }); })
    .catch((error) => { if (!cancelled) set({ error }); });
  return () => { cancelled = true; };
}

/**
 * The checklist of the pull request. The backend does what can be checked, and does it again
 * right before the submission. The rest is confirmed by the user.
 */
export function useSubmissionChecks(githubUser: string | null) {
  const yamlFiles = useManifestStore((s) => s.generatedYaml);
  const packageId = useManifestStore((s) => s.manifest.packageIdentifier);
  const version = useManifestStore((s) => s.manifest.packageVersion);
  const token = useAuthSessionStore((s) => s.activeSessionToken) ?? null;
  const claSignedBy = useSettingsStore((s) => s.claSignedBy);
  const setClaSignedBy = useSettingsStore((s) => s.setClaSignedBy);

  const [validation, setValidation] = useState<Check<ManifestValidation>>(null);
  const [openPrs, setOpenPrs] = useState<Check<OpenPullRequest[]>>(null);
  const [round, setRound] = useState(0);
  const [installTested, setInstallTested] = useState(false);
  const [isTesting, setIsTesting] = useState(false);
  const [testError, setTestError] = useState<unknown>(null);
  const [issue, setIssue] = useState("");

  useEffect(
    () => settle(invoke<ManifestValidation>("validate_manifest", { yamlFiles }), setValidation),
    [yamlFiles, round],
  );
  useEffect(
    () => settle(invoke<OpenPullRequest[]>("find_open_pull_requests", { packageId, version, token }), setOpenPrs),
    [packageId, version, token, round],
  );

  const recheck = useCallback(() => setRound((n) => n + 1), []);

  const testInstall = async () => {
    setIsTesting(true); setTestError(null);
    try {
      await invoke("test_manifest_install", { yamlFiles });
      setInstallTested(true);
    } catch (e) { setInstallTested(false); setTestError(e); }
    finally { setIsTesting(false); }
  };

  // Each account signs the agreement once.
  const claSigned = githubUser !== null && claSignedBy === githubUser;
  const validated = validation?.value?.passed ?? false;
  const currentSchema = validated && (validation?.value?.currentSchema ?? false);
  const noOtherPr = openPrs?.value?.length === 0;

  return {
    validation, validated, currentSchema, openPrs, noOtherPr, recheck,
    claSigned, setClaSigned: (signed: boolean) => setClaSignedBy(signed ? githubUser : null),
    installTested, setInstallTested, isTesting, testError, testInstall,
    issue, setIssue,
    complete: claSigned && installTested && validated && currentSchema && noOtherPr && !isTesting,
    confirmations: { claSigned, installTested, issue: issue ? Number(issue) : null } satisfies Confirmations,
  };
}

export type SubmissionChecks = ReturnType<typeof useSubmissionChecks>;
