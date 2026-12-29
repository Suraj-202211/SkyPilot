export type BrainStatus =
  | "Stopped"
  | "Starting"
  | "Connecting"
  | "Authenticating"
  | "Ready"
  | "RunningTask"
  | "Cancelling"
  | "Stopping"
  | "Failed";

export interface AppSnapshot {
  brainStatus: BrainStatus;
  activeMode: string;
  privateMode: boolean;
}
