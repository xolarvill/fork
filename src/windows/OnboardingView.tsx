import { useState } from "react";
import { Fingerprint, ShieldCheck } from "lucide-react";
import { ForkLogo } from "@/components/ForkLogo";
import { Button } from "@/components/ui/button";
import { Card, Input, Switch } from "@/components/ui/primitives";
import { isMacOS } from "@/lib/tauriBridge";

interface OnboardingViewProps {
  biometricAvailable: boolean;
  onInitialize: (passphrase: string, enableBiometric: boolean) => Promise<void>;
}

export function OnboardingView({
  biometricAvailable,
  onInitialize,
}: OnboardingViewProps) {
  const [passphrase, setPassphrase] = useState("");
  const [confirm, setConfirm] = useState("");
  const [enableBiometric, setEnableBiometric] = useState(biometricAvailable);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const mac = isMacOS();

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (passphrase.length < 8) {
      setError("主密码至少 8 位");
      return;
    }
    if (passphrase !== confirm) {
      setError("两次输入不一致");
      return;
    }
    setSubmitting(true);
    try {
      await onInitialize(passphrase, biometricAvailable && enableBiometric);
    } catch (err) {
      setError(String(err));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="flex flex-1 items-center justify-center bg-[#FAFAFA] px-6 py-10">
      <Card className="w-full max-w-[400px] p-7 shadow-[0_6px_28px_rgba(0,0,0,0.04)]">
        <div className="flex flex-col items-center text-center">
          <ForkLogo size={44} />
          <h1 className="mt-4 text-[18px] font-semibold tracking-tight text-zinc-900">
            创建本地金库
          </h1>
          <p className="mt-1.5 text-xs leading-relaxed text-zinc-500">
            主密码用于加密金库与跨机恢复，日常可使用{" "}
            {mac ? "Touch ID" : "Windows Hello"} 解锁。
          </p>
        </div>

        <form onSubmit={(e) => void submit(e)} className="mt-6 space-y-3.5">
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600">
              主密码
            </label>
            <Input
              type="password"
              autoFocus
              value={passphrase}
              onChange={(e) => setPassphrase(e.target.value)}
              placeholder="至少 8 位字符"
            />
          </div>

          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600">
              确认主密码
            </label>
            <Input
              type="password"
              value={confirm}
              onChange={(e) => setConfirm(e.target.value)}
              placeholder="再次输入主密码"
            />
          </div>

          {biometricAvailable && (
            <div className="flex items-center justify-between rounded-lg border border-zinc-200/90 bg-zinc-50/70 px-3 py-2.5">
              <div className="flex items-center gap-2 text-xs font-medium text-zinc-700">
                <Fingerprint className="h-4 w-4 text-zinc-500" />
                启用 {mac ? "Touch ID" : "Windows Hello"}
              </div>
              <Switch
                checked={enableBiometric}
                onCheckedChange={setEnableBiometric}
              />
            </div>
          )}

          {error && (
            <p className="rounded-lg border border-rose-200 bg-rose-50 px-3 py-1.5 text-xs text-rose-700">
              {error}
            </p>
          )}

          <Button
            type="submit"
            className="mt-1 h-9 w-full"
            disabled={submitting}
          >
            <ShieldCheck className="h-4 w-4" />
            {submitting ? "正在生成加密金库..." : "初始化金库"}
          </Button>
        </form>
      </Card>
    </div>
  );
}
