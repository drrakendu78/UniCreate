import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { useSettingsStore } from "./settings-store";

function getEphemeralTtlMs(): number {
  return useSettingsStore.getState().ephemeralTimeoutMinutes * 60 * 1000;
}

interface AuthSessionStore {
  activeSessionToken: string | null;
  savedSessionUser: string | null;
  savedSessionAvatar: string | null;
  hasSavedSession: boolean;
  ephemeralSessionExpiresAt: number | null;
  /** The window to sign in with, see ProfileButton. */
  signInOpen: boolean;
  setSignInOpen: (open: boolean) => void;
  setSession: (token: string | null, user: string | null, avatar: string | null, saved: boolean) => void;
  touchEphemeralSession: () => void;
  isEphemeralSessionExpired: () => boolean;
  clearSession: () => void;
  /** Also deletes the saved session. */
  signOut: () => Promise<void>;
}

export const useAuthSessionStore = create<AuthSessionStore>((set, get) => ({
  activeSessionToken: null,
  savedSessionUser: null,
  savedSessionAvatar: null,
  hasSavedSession: false,
  ephemeralSessionExpiresAt: null,
  signInOpen: false,

  setSignInOpen: (signInOpen) => set({ signInOpen }),

  setSession: (token, user, avatar, saved) =>
    set({
      activeSessionToken: token,
      savedSessionUser: user,
      savedSessionAvatar: avatar,
      hasSavedSession: saved,
      ephemeralSessionExpiresAt: token && !saved ? Date.now() + getEphemeralTtlMs() : null,
    }),

  touchEphemeralSession: () => {
    const state = get();
    if (!state.activeSessionToken || state.hasSavedSession) return;
    set({ ephemeralSessionExpiresAt: Date.now() + getEphemeralTtlMs() });
  },

  isEphemeralSessionExpired: () => {
    const state = get();
    if (!state.activeSessionToken || state.hasSavedSession || !state.ephemeralSessionExpiresAt) {
      return false;
    }
    return Date.now() >= state.ephemeralSessionExpiresAt;
  },

  clearSession: () =>
    set({
      activeSessionToken: null,
      savedSessionUser: null,
      savedSessionAvatar: null,
      hasSavedSession: false,
      ephemeralSessionExpiresAt: null,
    }),

  signOut: async () => {
    await invoke("clear_github_token").catch(() => {});
    get().clearSession();
  },
}));
