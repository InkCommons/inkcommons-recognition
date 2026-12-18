--
-- Invented samples in the layout of the Detexify PostgreSQL dump.
--

CREATE TABLE samples (
    id integer NOT NULL,
    key text,
    strokes json
);

COPY samples (id, key, strokes) FROM stdin;
1	latex2e-OT1-_alpha	[[[40,20,1000],[30,30,1016],[20,25,1033],[25,15,1050],[45,35,1066]]]
2	latex2e-OT1-_textless	[[[30,10,2000],[10,20,2016],[30,30,2033]]]
3	tipa-OT1-_textturnv	[[[10,30,3000],[20,10,3016],[30,30,3033]]]
4	amssymb-OT1-_leqslant	[[[30.5,10.25,4000],[10,18,4016],[30,26,4033]],[[30,24,4200],[10,32,4216]]]
5	latex2e-OT1-_int	[]
6	latex2e-OT1-_varepsilon	[[[30,10,6000],[15,15,6016],[25,20,6033],[15,25,6050],[30,30,6066]]]
7	latex2e-OT1-_sum	[[[30,10,7000],[10,10,7016],[20,20,7033],[10,30,7050],[30,30,7066]]]
8	latex2e-OT1-_infty	[[[10,20,8000],[15,15,8016],[25,25,8033],[30,20,8050],[25,15,8066],[15,25,8083],[10,20,8100]]]
\.

CREATE INDEX samples_key_index ON samples USING btree (key);
