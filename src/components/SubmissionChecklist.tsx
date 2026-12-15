import { AlertCircle, Check, Loader2, Play, RefreshCw } from "lucide-react";
import type { ReactNode } from "react";
import { useT } from "@/lib/i18n";
import { errorText } from "@/lib/backend-errors";
import { cn } from "@/lib/utils";
import type { SubmissionChecks } from "@/hooks/use-submission-checks";

const link = "text-primary underline-offset-2 hover:underline";
const smallButton = "flex items-center gap-1.5 rounded-md border border-border px-2 py-1 text-[11px] font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-40";

type State = "running" | "done" | "failed" | "open";

/** One point of the checklist. With `onChange`, the user ticks it. */
function Item({ state, label, onChange, disabled, children }: {
  state: State; label: string; onChange?: (checked: boolean) => void; disabled?: boolean; children?: ReactNode;
}) {
  const box = cn(
    "mt-px flex h-4 w-4 shrink-0 items-center justify-center rounded border",
    state === "done" ? "border-emerald-500 bg-emerald-500 text-white"
      : state === "failed" ? "border-destructive/60 text-destructive" : "border-muted-foreground/50 text-muted-foreground",
  );
  const mark = state === "running" ? <Loader2 className="h-3 w-3 animate-spin" />
    : state === "done" ? <Check className="h-3 w-3" strokeWidth={3} />
      : state === "failed" ? <AlertCircle className="h-3 w-3" /> : null;
  return (
    <li className="space-y-1.5">
      {onChange ? (
        <button role="checkbox" aria-checked={state === "done"} disabled={disabled} onClick={() => onChange(state !== "done")}
          className="flex items-start gap-2.5 text-left text-[12px] text-foreground disabled:cursor-not-allowed disabled:opacity-60">
          <span className={box}>{mark}</span>{label}
        </button>
      ) : (
        <div role="checkbox" aria-checked={state === "done"} aria-readonly="true" className="flex items-start gap-2.5 text-[12px] text-foreground">
          <span className={box}>{mark}</span>{label}
        </div>
      )}
      {children && <div className="space-y-1.5 pl-[26px] text-[11px] text-muted-foreground">{children}</div>}
    </li>
  );
}

/** The checklists of the pull request template of winget-pkgs. */
export function SubmissionChecklist({ checks, githubUser, disabled }: {
  checks: SubmissionChecks; githubUser: string | null; disabled: boolean;
}) {
  const t = useT();
  const { validation, openPrs } = checks;
  const output = validation?.value?.output;
  const checkFailed = Boolean(validation?.error || openPrs?.error || openPrs?.value?.length);

  return (
    <section className="space-y-4 rounded-xl border border-border bg-card/50 p-5">
      <div>
        <h3 className="text-[13px] font-semibold">{t("checklist.title")}</h3>
        <p className="text-[11px] text-muted-foreground">{t("checklist.desc")}</p>
      </div>

      <ul className="space-y-3">
        <Item state={checks.claSigned ? "done" : "open"} label={t("checklist.cla")}
          onChange={checks.setClaSigned} disabled={disabled || !githubUser}>
          {!checks.claSigned && (
            <p>
              {t(githubUser ? "checklist.claHint" : "checklist.claSignIn")}{" "}
              <a href="https://cla.opensource.microsoft.com" target="_blank" rel="noopener noreferrer" className={link}>cla.opensource.microsoft.com</a>
            </p>
          )}
        </Item>
        <Item state="done" label={t("checklist.issue")}>
          <label className="flex items-center gap-2">
            {t("checklist.issueNumber")}
            <input value={checks.issue} disabled={disabled} inputMode="numeric" placeholder="328283"
              // The address of the issue works too: the number is at its end.
              onChange={(e) => checks.setIssue(e.target.value.match(/\d{1,9}(?=\D*$)/)?.[0] ?? "")}
              className="h-7 w-28 rounded-md border border-border bg-background/50 px-2 font-mono text-[11px] text-foreground placeholder:text-muted-foreground/40 focus:border-primary/50 focus:outline-none focus:ring-1 focus:ring-primary/20" />
          </label>
        </Item>
      </ul>

      <ul className="space-y-3 border-t border-border/50 pt-4">
        <Item state={!openPrs ? "running" : checks.noOtherPr ? "done" : "failed"} label={t("checklist.noOtherPr")}>
          {openPrs?.error ? <p className="text-destructive">{errorText(openPrs.error)}</p> : null}
          {openPrs?.value?.map((pr) => (
            <p key={pr.url} className="text-destructive">
              {t("checklist.otherPr")} <a href={pr.url} target="_blank" rel="noopener noreferrer" className={link}>{pr.title}</a>
            </p>
          ))}
        </Item>
        <Item state="done" label={t("checklist.oneManifest")} />
        <Item state={!validation ? "running" : checks.validated ? "done" : "failed"} label={t("checklist.validated")}>
          {validation?.error ? <p className="text-destructive">{errorText(validation.error)}</p> : null}
          {output && (
            <>
              <p className={checks.validated ? "text-amber-400" : "text-destructive"}>
                {t(checks.validated ? "checklist.validWithWarnings" : "checklist.invalid")}
              </p>
              <pre className="max-h-44 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border bg-background/50 p-2.5 font-mono text-[11px] leading-relaxed">{output}</pre>
            </>
          )}
        </Item>
        <Item state={checks.isTesting ? "running" : checks.installTested ? "done" : checks.testError ? "failed" : "open"}
          label={t("checklist.tested")} onChange={checks.setInstallTested} disabled={disabled || checks.isTesting}>
          {!checks.installTested && (
            <>
              <p>{t(checks.isTesting ? "checklist.testing" : "checklist.testedHint")}</p>
              {checks.testError ? <p className="text-destructive">{errorText(checks.testError)}</p> : null}
              <button onClick={() => void checks.testInstall()} disabled={disabled || checks.isTesting || !checks.validated} className={smallButton}>
                {checks.isTesting ? <Loader2 className="h-3 w-3 animate-spin" /> : <Play className="h-3 w-3" />}{t("checklist.testNow")}
              </button>
            </>
          )}
        </Item>
        <Item state={!validation ? "running" : checks.currentSchema ? "done" : "failed"} label={t("checklist.schema")} />
      </ul>

      {checkFailed && (
        <button onClick={checks.recheck} disabled={disabled} className={smallButton}>
          <RefreshCw className="h-3 w-3" />{t("checklist.recheck")}
        </button>
      )}
    </section>
  );
}
