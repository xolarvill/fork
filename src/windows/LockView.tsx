import { useState } from "react";
import { Fingerprint, Lock } from "lucide-react";
import { ForkLogo } from "@/components/ForkLogo";
import { Button } from "@/components/ui/button";
import { Card, Input } from "@/components/ui/primitives";
import { isMacOS } from "@/lib/tauriBridge";

interface LockViewProps {
  biometricAvailable: boolean;
  biometricEnrolled: boolean;
  onUnlockBiometric: () => Promise<void>;
  onUnlockPassphrase: (passphrase: string) => Promise<void>;
}

export function LockView({
  biometricAvailable,
  biometricEnrolled,
  onUnlockBiometric,
  onUnlockPassphrase,
}: LockViewProps) {
  const [passphrase, setPassphrase] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const mac = isMacOS();

  const handleBiometric = async () => {
    setError(null);
    setBusy(true);
    try {
      await onUnlockBiometric();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handlePassphrase = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!passphrase) return;
    setError(null);
    setBusy(true);
    try {
      await onUnlockPassphrase(passphrase);
      setPassphrase("");
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-1 items-center justify-center bg-[#FAFAFA] px-6 py-10">
      <Card className="w-full max-w-[360px] p-7 shadow-[0_6px_28px_rgba(0,0,0,0.04)]">
        <div className="flex flex-col items-center text-center">
          <div className="relative">
            <ForkLogo size={42} />
            <span className="absolute -right-1 -bottom-1 flex h-5 w-5 items-center justify-center rounded-full border border-amber-200 bg-amber-50 text-amber-700">
              <Lock className="h-2.5 w-2.5" />
            </span>
          </div>
          <h1 className="mt-4 text-[17px] font-semibold tracking-tight text-zinc-900">
            金库已锁定
          </h1>
        </div>

        <div className="mt-5 space-y-3">
          {biometricEnrolled && (
            <Button
              className="h-9 w-full"
              disabled={busy}
              onClick={() => void handleBiometric()}
            >
              <Fingerprint className="h-4 w-4" />
              {mac ? "Touch ID 解锁" : "Windows Hello 解锁"}
            </Button>
          )}

          <form onSubmit={(e) => void handlePassphrase(e)} className="flex gap-2">
            <Input
              type="password"
              value={passphrase}
              onChange={(e) => setPassphrase(e.target.value)}
              placeholder="主密码"
              autoFocus={!biometricEnrolled}
            />
            <Button
              type="submit"
              variant={biometricEnrolled ? "outline" : "default"}
              disabled={busy || !passphrase}
            >
              解锁
            </Button>
          </form>

          {biometricAvailable && !biometricEnrolled && (
            <p className="text-center text-[11px] text-zinc-400">
              使用主密码解锁一次后即可启用 {mac ? "Touch ID" : "Windows Hello"}
            </p>
          )}

          {error && (
            <p className="rounded-lg border border-rose-200 bg-rose-50 px-3 py-1.5 text-xs text-rose-700">
              {error}
            </p>
          )}
        </div>
      </Card>
    </div>
  );
}
