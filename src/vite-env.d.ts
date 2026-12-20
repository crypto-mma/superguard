/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_SUPERGUARD_TG_BOT?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
