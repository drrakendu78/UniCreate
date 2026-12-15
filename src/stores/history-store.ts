import { create } from "zustand";
import { persist } from "zustand/middleware";
import { invoke } from "@tauri-apps/api/core";
import type { SubmissionEntry } from "@/lib/types";

interface UserHistory {
  submissions: SubmissionEntry[];
  recentPackageIds: string[];
}

interface HistoryStore {
  /** Per-user history keyed by GitHub username */
  users: Record<string, UserHistory>;
  /** Currently active GitHub username (set externally) */
  activeUser: string | null;

  // Computed accessors for the active user
  submissions: SubmissionEntry[];
  recentPackageIds: string[];

  setActiveUser: (user: string | null) => void;
  addSubmission: (entry: SubmissionEntry) => void;
  removeSubmission: (prUrl: string) => void;
  mergeRecoveredSubmissions: (entries: SubmissionEntry[], maxItems: number) => Promise<void>;
  clearHistory: () => void;
}

function getUserHistory(users: Record<string, UserHistory>, user: string | null): UserHistory {
  if (!user) return { submissions: [], recentPackageIds: [] };
  return users[user] || { submissions: [], recentPackageIds: [] };
}

function refreshComputed(users: Record<string, UserHistory>, user: string | null) {
  const h = getUserHistory(users, user);
  return { submissions: h.submissions, recentPackageIds: h.recentPackageIds };
}

export const useHistoryStore = create<HistoryStore>()(persist((set, get) => ({
  users: {},
  activeUser: null,
  submissions: [],
  recentPackageIds: [],

  setActiveUser: (user) =>
    set((s) => ({ activeUser: user, ...refreshComputed(s.users, user) })),

  addSubmission: (entry) =>
    set((s) => {
      const user = s.activeUser;
      if (!user) return {};
      const h = getUserHistory(s.users, user);
      const ids = h.recentPackageIds.includes(entry.packageId)
        ? h.recentPackageIds
        : [entry.packageId, ...h.recentPackageIds].slice(0, 20);
      const updated: UserHistory = { submissions: [entry, ...h.submissions], recentPackageIds: ids };
      const users = { ...s.users, [user]: updated };
      return { users, ...refreshComputed(users, user) };
    }),

  removeSubmission: (prUrl) =>
    set((s) => {
      const user = s.activeUser;
      if (!user) return {};
      const h = getUserHistory(s.users, user);
      const updated: UserHistory = { ...h, submissions: h.submissions.filter((e) => e.prUrl !== prUrl) };
      const users = { ...s.users, [user]: updated };
      return { users, ...refreshComputed(users, user) };
    }),

  mergeRecoveredSubmissions: async (entries, maxItems) => {
    const user = get().activeUser;
    if (!user) return;
    const merged = await invoke<UserHistory>("merge_history", {
      history: getUserHistory(get().users, user), recovered: entries, maxItems,
    });
    set((s) => {
      const users = { ...s.users, [user]: merged };
      return { users, ...refreshComputed(users, s.activeUser) };
    });
  },

  clearHistory: () =>
    set((s) => {
      const user = s.activeUser;
      if (!user) return {};
      const updated: UserHistory = { submissions: [], recentPackageIds: [] };
      const users = { ...s.users, [user]: updated };
      return { users, ...refreshComputed(users, user) };
    }),
}), {
  name: "unicreate-history",
  partialize: (state) => ({
    users: state.users,
  }),
}));
