export type Architecture = "x86" | "x64" | "arm" | "arm64" | "neutral";

export type InstallerType =
  | "exe"
  | "msi"
  | "msix"
  | "inno"
  | "nullsoft"
  | "wix"
  | "burn"
  | "zip"
  | "portable"
  | "font";

export type Scope = "user" | "machine";

export type InstallMode = "silent" | "silentWithProgress" | "interactive";

export type UpgradeBehavior = "install" | "uninstallPrevious" | "deny";

export type ElevationRequirement =
  | "elevationRequired"
  | "elevationProhibited"
  | "elevatesSelf";

export interface InstallerSwitches {
  silent?: string;
  silentWithProgress?: string;
  interactive?: string;
  installLocation?: string;
  log?: string;
  upgrade?: string;
  custom?: string;
  repair?: string;
}

/** Arguments that choose the scope, for an installer that supports both. */
export interface ScopeSwitches {
  user: string;
  machine: string;
}

/** What the user should know about the arguments that were filled in. */
export type SwitchNote = "guessed" | "noRestartArgument";

export interface NestedInstallerFile {
  relativeFilePath: string;
  portableCommandAlias?: string;
}

/** Manifest fields of the previous version that the app does not show. Only passed back to the backend. */
export type CarriedFields = Record<string, unknown>;

export interface InstallerEntry {
  architecture: Architecture;
  installerType: InstallerType;
  installerLocale?: string;
  installerUrl: string;
  installerSha256: string;
  scope?: Scope;
  installerSwitches?: InstallerSwitches;
  installModes?: InstallMode[];
  signatureSha256?: string;
  productCode?: string;
  upgradeBehavior?: UpgradeBehavior;
  elevationRequirement?: ElevationRequirement;
  nestedInstallerType?: InstallerType;
  nestedInstallerFiles?: NestedInstallerFile[];
  carriedFields?: CarriedFields;
  /** Not part of the manifest. */
  scopeSwitches?: ScopeSwitches;
  /** Not part of the manifest. */
  switchNote?: SwitchNote;
  /** The "latest version" URL that `installerUrl` was found with. Not part of the manifest. */
  originalUrl?: string;
  /** Another file may be behind `installerUrl` later on. Not part of the manifest. */
  urlMayChange?: boolean;
}

export interface InstallerDefaults {
  installerLocale?: string;
  installerType?: InstallerType;
  scope?: Scope;
  installerSwitches?: InstallerSwitches;
  installModes?: InstallMode[];
  upgradeBehavior?: UpgradeBehavior;
  elevationRequirement?: ElevationRequirement;
  carriedFields?: CarriedFields;
}

export interface InstallerTemplateEntry {
  architecture: Architecture;
  installerType?: InstallerType;
  installerLocale?: string;
  scope?: Scope;
  installerSwitches?: InstallerSwitches;
  installModes?: InstallMode[];
  productCode?: string;
  upgradeBehavior?: UpgradeBehavior;
  elevationRequirement?: ElevationRequirement;
  carriedFields?: CarriedFields;
}

export interface LocaleData {
  packageLocale: string;
  publisher: string;
  publisherUrl?: string;
  publisherSupportUrl?: string;
  privacyUrl?: string;
  author?: string;
  packageName: string;
  packageUrl?: string;
  license: string;
  licenseUrl?: string;
  copyright?: string;
  copyrightUrl?: string;
  shortDescription: string;
  description?: string;
  moniker?: string;
  tags?: string[];
  releaseNotes?: string;
  releaseNotesUrl?: string;
  releaseDate?: string;
  carriedFields?: CarriedFields;
}

export interface ManifestData {
  packageIdentifier: string;
  packageVersion: string;
  defaultLocale: string;
  minimumOSVersion?: string;
  installerDefaults?: InstallerDefaults;
  installers: InstallerEntry[];
  locale: LocaleData;
  additionalLocales?: LocaleData[];
}

export interface HashResult {
  sha256: string;
  fileSize: number;
  fileName: string;
  detectedType?: InstallerType;
  detectedArch?: Architecture;
  signatureSha256?: string;
  /** What the backend read in the file. Only passed back to it. */
  analysis: { technology?: InstallerType; architecture?: Architecture };
  filePath?: string;
}

/** The fields of the "Add installers" form, for the backend. */
export interface EntryOptions {
  architecture: Architecture;
  installerType: InstallerType;
  /** Picked by the user for this installer, rather than just what the form shows. */
  architectureChosen: boolean;
  installerTypeChosen: boolean;
  nestedInstallerType: InstallerType;
  nestedRelativeFilePath: string;
  nestedPortableAlias: string;
  templates: InstallerTemplateEntry[];
}

export interface AnalyzedInstaller {
  entry: InstallerEntry;
  metadata: RepoMetadata | null;
}

/** An installer URL whose file is not the one that was hashed, or could not be checked. */
export interface OutdatedUrl {
  url: string;
  error: string | null;
}

/** Result of `winget validate`. */
export interface ManifestValidation {
  passed: boolean;
  currentSchema: boolean;
  /** Errors, or warnings when it passed. Empty without any. */
  output: string;
}

export interface OpenPullRequest {
  url: string;
  title: string;
}

/** The points of the pull request checklist that only the user can know. */
export interface Confirmations {
  claSigned: boolean;
  installTested: boolean;
  /** Number of the issue in winget-pkgs, null when there is none. */
  issue: number | null;
}

export interface ManifestCheck {
  packageIdValid: boolean;
  metadataComplete: boolean;
  /** One per installer. */
  duplicateInstallers: boolean[];
}

export interface DiffLine {
  type: "same" | "add" | "remove";
  content: string;
  oldNum: number | null;
  newNum: number | null;
}

export interface YamlDiff {
  lines: DiffLine[];
  added: number;
  removed: number;
}

/** Languages of the interface. Same list as `LANGUAGES` in `src-tauri/src/language.rs`. */
export type AppLanguage = "en" | "fr" | "ja" | "zh-Hans" | "zh-Hant";

export interface PolicyConfig {
  neverSaveSession: true | null;
  ephemeralTimeoutMinutes: 5 | 10 | 15 | 30 | null;
  proxyUrl: string | null;
  autoCheckUpdates: false | null;
  language: AppLanguage | null;
}

export interface YamlFile {
  fileName: string;
  content: string;
}

export interface GitHubUser {
  login: string;
  avatarUrl: string;
}

export interface DeviceFlowStart {
  deviceCode: string;
  userCode: string;
  verificationUri: string;
  interval: number;
}

export interface UserRepoInfo {
  owner: string;
  name: string;
  fullName: string;
}

export interface ReleaseAssetInfo {
  name: string;
  downloadUrl: string;
  detectedType: InstallerType | null;
  detectedArch: Architecture | null;
}

export interface RepoReleaseInfo {
  tag: string;
  assets: ReleaseAssetInfo[];
}

export interface RepoMetadata {
  owner: string;
  repoName: string;
  description: string | null;
  license: string | null;
  homepage: string | null;
  htmlUrl: string;
  topics: string[];
  version: string | null;
  releaseNotes: string | null;
  releaseUrl: string | null;
  releaseDate: string | null;
}

export interface ExistingManifest {
  packageIdentifier: string;
  latestVersion: string;
  publisher: string;
  packageName: string;
  license: string;
  shortDescription: string;
  description: string | null;
  publisherUrl: string | null;
  publisherSupportUrl: string | null;
  packageUrl: string | null;
  licenseUrl: string | null;
  privacyUrl: string | null;
  copyright: string | null;
  copyrightUrl: string | null;
  author: string | null;
  moniker: string | null;
  tags: string[];
  releaseNotes: string | null;
  releaseNotesUrl: string | null;
  packageLocale: string;
  minimumOSVersion: string | null;
  installerDefaults: InstallerDefaults | null;
  installerTemplates: InstallerTemplateEntry[];
  additionalLocales: LocaleData[];
  /** Of the default locale. */
  carriedFields: CarriedFields | null;
}

export interface AppUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseNotes: string | null;
  releaseUrl: string;
  publishedAt: string | null;
  downloadUrl: string | null;
  downloadName: string | null;
}

export type PrLiveState = "open" | "merged" | "closed" | "unknown";

export interface PrLiveStatus {
  prUrl: string;
  status: PrLiveState;
  hasIssues: boolean;
  mergeableState: string | null;
}

export interface SubmissionEntry {
  packageId: string;
  version: string;
  prUrl: string;
  date: string;
  user: string;
}

export type WizardStep = "home" | "installer" | "metadata" | "review" | "submit" | "settings";
