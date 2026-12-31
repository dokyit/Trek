import { startSession } from "./session";

export async function login(email: string, password: string) {
  const session = await startSession({ email, password });
  return session.user;
}
