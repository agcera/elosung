ALTER TABLE product_images DROP CONSTRAINT product_images_size;
ALTER TABLE product_images ADD CONSTRAINT product_images_size CHECK (size_bytes BETWEEN 1 AND 5242880);
