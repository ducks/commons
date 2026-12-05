\set ON_ERROR_STOP on
DO $$ BEGIN
  IF (SELECT version FROM public.commons_schema WHERE singleton) IS DISTINCT FROM 9 THEN
    RAISE EXCEPTION 'restore requires Commons schema 9 and its matching release';
  END IF;
END $$;
UPDATE public.principals SET enabled = FALSE WHERE identity_mode = 'local';
UPDATE public.remote_sessions SET revoked = TRUE;
UPDATE public.remote_invites SET revoked = TRUE;
