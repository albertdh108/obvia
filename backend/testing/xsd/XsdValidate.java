/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Albert D'Haen
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as published
 * by the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

// Validates an XML file against an XSD with the JDK's own validator, for
// the tests of the Intervat files (src/tenant/vat_return/xml.rs). Run as a
// single source file: java XsdValidate.java schema.xsd file.xml
// Exit code 0 when valid; the errors are printed otherwise.

import java.io.File;
import javax.xml.XMLConstants;
import javax.xml.transform.stream.StreamSource;
import javax.xml.validation.SchemaFactory;

public class XsdValidate {
    public static void main(String[] args) throws Exception {
        if (args.length != 2) {
            System.err.println("usage: java XsdValidate.java schema.xsd file.xml");
            System.exit(2);
        }
        SchemaFactory factory = SchemaFactory.newInstance(XMLConstants.W3C_XML_SCHEMA_NS_URI);
        // Imports are read from the schema's own folder only.
        factory.setProperty(XMLConstants.ACCESS_EXTERNAL_SCHEMA, "file");
        try {
            factory.newSchema(new File(args[0])).newValidator()
                .validate(new StreamSource(new File(args[1])));
            System.out.println("valid: " + args[1]);
        } catch (org.xml.sax.SAXException e) {
            System.err.println("invalid: " + args[1] + ": " + e.getMessage());
            System.exit(1);
        }
    }
}
