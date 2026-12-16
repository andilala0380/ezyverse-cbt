// Halaman `/login` (FE §8; PRD AUTH-03..08, AUTH-11): formulir login dan modal kode galat perangkat.
import { useId, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { useLocation, useNavigate } from "react-router";

import { ApprovalWaitingModal } from "@/shared/ui/approval-waiting-modal";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";
import { ResetLoginModal } from "@/shared/ui/reset-login-modal";

import { rememberedUsername, rememberUsername, useLogin } from "./login/use-login";

/** Tujuan setelah login: halaman asal yang disimpan `RequireAuth`, atau beranda area. */
function targetOf(state: unknown): string {
  if (typeof state === "object" && state !== null && "from" in state) {
    const from = (state as { from: unknown }).from;
    if (typeof from === "string" && from.startsWith("/") && from !== "/login") return from;
  }
  return "/";
}

export default function LoginPage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const location = useLocation();
  const id = useId();
  const [username, setUsername] = useState(() => rememberedUsername());
  const [password, setPassword] = useState("");
  const [remember, setRemember] = useState(() => rememberedUsername() !== "");

  const { state, submit, requestReset, cancel } = useLogin(() => {
    rememberUsername(username, remember);
    void navigate(targetOf(location.state), { replace: true });
  });

  const onSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    submit(username, password);
  };

  return (
    <main className="mx-auto flex min-h-svh w-full max-w-md flex-col justify-center p-6">
      <h1 className="mb-6 text-title-sm font-semibold text-foreground">{t("auth.login.title")}</h1>
      <form className="flex flex-col gap-4" onSubmit={onSubmit} noValidate>
        <div className="flex flex-col gap-2">
          <Label htmlFor={`${id}-username`}>{t("auth.login.username")}</Label>
          <Input
            id={`${id}-username`}
            name="username"
            autoComplete="username"
            autoCapitalize="none"
            spellCheck={false}
            required
            value={username}
            onChange={(e) => setUsername(e.target.value)}
          />
        </div>
        <div className="flex flex-col gap-2">
          <Label htmlFor={`${id}-password`}>{t("auth.login.password")}</Label>
          <Input
            id={`${id}-password`}
            name="password"
            type="password"
            autoComplete="current-password"
            required
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
        </div>
        <label className="flex items-center gap-2 text-sm">
          <Checkbox checked={remember} onCheckedChange={setRemember} />
          {t("auth.login.remember")}
        </label>
        {state.error ? (
          <div role="alert" className="rounded-lg border border-destructive/40 p-3 text-sm">
            <p className="text-destructive">{state.error.message}</p>
            {state.error.reason ? (
              <p className="mt-1">{t("auth.login.reason", { reason: state.error.reason })}</p>
            ) : null}
          </div>
        ) : null}
        <Button
          type="submit"
          size="lg"
          disabled={state.pending || username.trim() === "" || password === ""}
        >
          {t("auth.login.submit")}
        </Button>
      </form>
      <ResetLoginModal
        open={state.modal?.kind === "reset"}
        message={state.modal?.message ?? ""}
        pending={state.pending}
        onRequestReset={requestReset}
        onCancel={cancel}
      />
      {state.modal?.kind === "waiting" ? (
        <ApprovalWaitingModal
          open
          message={state.modal.message}
          since={state.modal.since}
          onCancel={cancel}
        />
      ) : null}
    </main>
  );
}
