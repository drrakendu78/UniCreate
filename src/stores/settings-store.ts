import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { AppLanguage } from "@/lib/types";

/** "system" follows the display language of the operating system. */
export type LanguageSetting = AppLanguage | "system";

export type EphemeralTimeout = 5 | 10 | 15 | 30;

interface SettingsStore {
  language: LanguageSetting;
  /** Language of the operating system, or the closest one. Read at each start, never saved. */
  systemLanguage: AppLanguage;
  defaultLocale: string;
  maxRecentSubmissions: number;
  autoCheckUpdates: boolean;
  neverSaveSession: boolean;
  ephemeralTimeoutMinutes: EphemeralTimeout;
  proxyUrl: string;
  /** GitHub account that has signed the agreement winget-pkgs asks for, as the user said. */
  claSignedBy: string | null;
  setLanguage: (lang: LanguageSetting) => void;
  setSystemLanguage: (lang: AppLanguage) => void;
  setDefaultLocale: (locale: string) => void;
  setMaxRecentSubmissions: (max: number) => void;
  setAutoCheckUpdates: (value: boolean) => void;
  setNeverSaveSession: (value: boolean) => void;
  setEphemeralTimeoutMinutes: (minutes: EphemeralTimeout) => void;
  setProxyUrl: (url: string) => void;
  setClaSignedBy: (user: string | null) => void;
}

export const useSettingsStore = create<SettingsStore>()(persist((set) => ({
  language: "system",
  systemLanguage: "en",
  defaultLocale: "en-US",
  maxRecentSubmissions: 10,
  autoCheckUpdates: true,
  neverSaveSession: false,
  ephemeralTimeoutMinutes: 15,
  proxyUrl: "",
  claSignedBy: null,

  setLanguage: (language) => set({ language }),
  setSystemLanguage: (systemLanguage) => set({ systemLanguage }),
  setDefaultLocale: (defaultLocale) => set({ defaultLocale }),
  setMaxRecentSubmissions: (maxRecentSubmissions) => set({ maxRecentSubmissions: Math.max(1, Math.min(50, maxRecentSubmissions)) }),
  setAutoCheckUpdates: (autoCheckUpdates) => set({ autoCheckUpdates }),
  setNeverSaveSession: (neverSaveSession) => set({ neverSaveSession }),
  setEphemeralTimeoutMinutes: (ephemeralTimeoutMinutes) => set({ ephemeralTimeoutMinutes }),
  setProxyUrl: (proxyUrl) => set({ proxyUrl: proxyUrl.trim() }),
  setClaSignedBy: (claSignedBy) => set({ claSignedBy }),
}), {
  name: "unicreate-settings",
  version: 1,
  partialize: ({ systemLanguage: _, ...saved }) => saved,
  migrate: (saved, version) => {
    const settings = saved as SettingsStore;
    // Up to 1.0.9 English was the default and was saved without being chosen.
    if (version === 0 && settings.language === "en") settings.language = "system";
    return settings;
  },
}));

/** Language the interface is shown in. */
export function currentLanguage(settings: Pick<SettingsStore, "language" | "systemLanguage">): AppLanguage {
  return settings.language === "system" ? settings.systemLanguage : settings.language;
}
