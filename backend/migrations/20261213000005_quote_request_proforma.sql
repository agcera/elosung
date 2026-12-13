-- A website quote request answered by a proforma; set once when the proforma is issued.
ALTER TABLE quote_requests ADD COLUMN proforma_id uuid UNIQUE REFERENCES proformas (id) ON DELETE RESTRICT;
