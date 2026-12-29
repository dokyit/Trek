import { legacyLogin } from "./legacy-login";

export async function login(email: string, password: string) {
  return legacyLogin(email, password);
}
