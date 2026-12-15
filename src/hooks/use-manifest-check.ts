import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useManifestStore } from "@/stores/manifest-store";
import type { ManifestCheck } from "@/lib/types";

interface CheckedManifest extends ManifestCheck {
  /** The identifier that was checked: the one being typed may already be newer. */
  packageIdentifier: string;
}

/** Validation of the manifest being edited, done by the backend after every change. */
export function useManifestCheck(): CheckedManifest | null {
  const manifest = useManifestStore((s) => s.manifest);
  const [check, setCheck] = useState<CheckedManifest | null>(null);

  useEffect(() => {
    let cancelled = false;
    invoke<ManifestCheck>("check_manifest", { manifest })
      .then((result) => {
        if (!cancelled) setCheck({ ...result, packageIdentifier: manifest.packageIdentifier });
      })
      .catch(() => { if (!cancelled) setCheck(null); });
    return () => { cancelled = true; };
  }, [manifest]);

  return check;
}
