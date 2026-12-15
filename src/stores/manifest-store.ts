import { create } from "zustand";
import { persist } from "zustand/middleware";
import type {
  ManifestData,
  InstallerEntry,
  InstallerTemplateEntry,
  LocaleData,
  WizardStep,
  YamlFile,
  RepoMetadata,
  ExistingManifest,
} from "@/lib/types";
import { invoke } from "@tauri-apps/api/core";

interface ManifestStore {
  currentStep: WizardStep;
  manifest: ManifestData;
  updateInstallerTemplates: InstallerTemplateEntry[];
  generatedYaml: YamlFile[];
  isAnalyzing: boolean;
  isSubmitting: boolean;
  isUpdate: boolean;
  previousVersion: string | null;

  setStep: (step: WizardStep) => void;
  setPackageIdentifier: (id: string) => void;
  setPackageVersion: (version: string) => void;
  setDefaultLocale: (locale: string) => void;
  setMinimumOSVersion: (version: string) => void;
  addInstaller: (installer: InstallerEntry) => void;
  updateInstaller: (index: number, installer: InstallerEntry) => void;
  removeInstaller: (index: number) => void;
  setLocale: (locale: Partial<LocaleData>) => void;
  addAdditionalLocale: (locale: LocaleData) => void;
  updateAdditionalLocale: (index: number, locale: Partial<LocaleData>) => void;
  removeAdditionalLocale: (index: number) => void;
  setGeneratedYaml: (files: YamlFile[]) => void;
  setIsAnalyzing: (value: boolean) => void;
  setIsSubmitting: (value: boolean) => void;
  setIsUpdate: (value: boolean) => void;
  applyRepoMetadata: (metadata: RepoMetadata) => Promise<void>;
  applyExistingManifest: (existing: ExistingManifest) => Promise<void>;
  reset: () => void;
}

const defaultLocale: LocaleData = {
  packageLocale: "en-US",
  publisher: "",
  packageName: "",
  license: "",
  shortDescription: "",
};

const defaultManifest: ManifestData = {
  packageIdentifier: "",
  packageVersion: "",
  defaultLocale: "en-US",
  installers: [],
  locale: defaultLocale,
};

export const useManifestStore = create<ManifestStore>()(persist((set, get) => ({
  currentStep: "home",
  manifest: { ...defaultManifest },
  updateInstallerTemplates: [],
  generatedYaml: [],
  isAnalyzing: false,
  isSubmitting: false,
  isUpdate: false,
  previousVersion: null,

  setStep: (step) => set({ currentStep: step }),

  setPackageIdentifier: (id) =>
    set((s) => ({ manifest: { ...s.manifest, packageIdentifier: id } })),

  setPackageVersion: (version) =>
    set((s) => ({ manifest: { ...s.manifest, packageVersion: version } })),

  setDefaultLocale: (locale) =>
    set((s) => ({ manifest: { ...s.manifest, defaultLocale: locale } })),

  setMinimumOSVersion: (version) =>
    set((s) => ({
      manifest: { ...s.manifest, minimumOSVersion: version },
    })),

  addInstaller: (installer) =>
    set((s) => ({
      manifest: {
        ...s.manifest,
        installers: [...s.manifest.installers, installer],
      },
    })),

  updateInstaller: (index, installer) =>
    set((s) => {
      const installers = [...s.manifest.installers];
      installers[index] = installer;
      return { manifest: { ...s.manifest, installers } };
    }),

  removeInstaller: (index) =>
    set((s) => ({
      manifest: {
        ...s.manifest,
        installers: s.manifest.installers.filter((_, i) => i !== index),
      },
    })),

  setLocale: (locale) =>
    set((s) => ({
      manifest: {
        ...s.manifest,
        locale: { ...s.manifest.locale, ...locale },
      },
    })),

  addAdditionalLocale: (locale) =>
    set((s) => ({
      manifest: {
        ...s.manifest,
        additionalLocales: [...(s.manifest.additionalLocales || []), locale],
      },
    })),

  updateAdditionalLocale: (index, locale) =>
    set((s) => {
      const locales = [...(s.manifest.additionalLocales || [])];
      locales[index] = { ...locales[index], ...locale };
      return { manifest: { ...s.manifest, additionalLocales: locales } };
    }),

  removeAdditionalLocale: (index) =>
    set((s) => ({
      manifest: {
        ...s.manifest,
        additionalLocales: (s.manifest.additionalLocales || []).filter((_, i) => i !== index),
      },
    })),

  setGeneratedYaml: (files) => set({ generatedYaml: files }),
  setIsAnalyzing: (value) => set({ isAnalyzing: value }),
  setIsSubmitting: (value) => set({ isSubmitting: value }),
  setIsUpdate: (value) => set({ isUpdate: value }),

  applyRepoMetadata: async (metadata) => {
    const { manifest, isUpdate } = get();
    const completed = await invoke<ManifestData>("apply_repo_metadata", {
      manifest, metadata, isUpdate,
      // Personal package names, see .env.example.
      repoMappings: import.meta.env.VITE_REPO_MAPPINGS ?? "",
    });
    // The installers may have been edited meanwhile.
    set((s) => ({ manifest: { ...completed, installers: s.manifest.installers } }));
  },

  applyExistingManifest: async (existing) => {
    set({
      manifest: await invoke<ManifestData>("manifest_for_update", { existing }),
      previousVersion: existing.latestVersion,
      updateInstallerTemplates: existing.installerTemplates,
    });
  },

  reset: () =>
    set({
      currentStep: "home",
      manifest: { ...defaultManifest, locale: { ...defaultLocale } },
      updateInstallerTemplates: [],
      generatedYaml: [],
      isAnalyzing: false,
      isSubmitting: false,
      isUpdate: false,
      previousVersion: null,
    }),
}), {
  name: "unicreate-manifest",
  partialize: (state) => ({
    currentStep: state.currentStep,
    manifest: state.manifest,
    isUpdate: state.isUpdate,
    previousVersion: state.previousVersion,
  }),
}));
