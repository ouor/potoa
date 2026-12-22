-- What is copied into the folder goes to the internet by itself, as Windows said at the start.
ALTER TABLE copy_run ADD COLUMN uploads_to TEXT;   -- name of the service, '' without one; NULL: not that Windows knows of
