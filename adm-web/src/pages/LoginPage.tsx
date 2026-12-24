import { useNavigate, useSearchParams } from "react-router-dom";
import { useAuth } from "@/auth/AuthContext";
import { ApiError } from "@/lib/http";
import { LoginShell } from "@/login/LoginShell";
import { commitLoginReturn, resolveLoginReturn } from "@/lib/login-return";

const CODE_TEXT: Record<string, string> = {
  ADM00001: "账号或口令不正确，请重新输入。",
  ADM00002: "账号已被锁定，请稍后再试或让管理员处理。",
  ADM00003: "账号已停用。",
  ADM00004: "账号已过期。",
  ADM00005: "登录状态已失效，请重新登录。",
  ADM00006: "该登录标识命中多个账号，请改用登录名。",
  ADM00012: "当前同时在线人数已达上限，请稍后再试或联系管理员扩容。",
};

/** 登录失败文案：已知业务错误码优先；网络不通 / 服务端 5xx 给用户能看懂、知道下一步怎么办的话。 */
function loginErrorText(reason: ApiError): string {
  if (reason.code && CODE_TEXT[reason.code]) return CODE_TEXT[reason.code];
  if (reason.status === 0) return "网络异常，无法连接服务，请检查网络后重试";
  if (reason.status >= 500) return "服务暂时不可用，请稍后重试";
  return reason.message;
}

/**
 * # Adm 登录页
 *
 * 视图统一走 `login/LoginShell`；这里只保留业务错误码翻译、returnUrl 安全校验与跳转。
 */
export function LoginPage() {
  const { login } = useAuth();
  const navigate = useNavigate();
  const [params] = useSearchParams();

  const rawReturn = params.get("returnUrl") ?? "/";
  const returnTarget = resolveLoginReturn(rawReturn);

  async function submit(account: string, password: string) {
    try {
      await login(account, password);
    } catch (reason) {
      if (reason instanceof ApiError) {
        throw new Error(loginErrorText(reason));
      }
      throw reason instanceof Error ? reason : new Error("登录失败");
    }
    // 跨应用必须整页返回，让目标应用用刚写入的同源 HttpOnly Cookie 重新加载 /me。
    commitLoginReturn(returnTarget, navigate, (path) => window.location.assign(path));
  }

  return <LoginShell brand="adm" onSubmit={submit} />;
}
