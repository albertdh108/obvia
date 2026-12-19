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

import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import OwnerProfile from "@/components/modules/settings/owner_profile/OwnerProfile";
import InvoicingSettings from "@/components/modules/settings/invoicing/InvoicingSettings";
import {
    Accordion,
    AccordionContent,
    AccordionItem,
    AccordionTrigger,
} from "@/components/ui/accordion";
import { useTranslation } from "react-i18next";

/**
 * The settings of the active company (Settings > Company): its details and
 * the invoicing settings with Peppol. The page asks company view.
 */
export default function CompanySettings() {
    const { t } = useTranslation();
    return (
        <Card className="max-w-lg mx-auto">
            <CardHeader>
                <CardTitle>{t("nav.company_settings")}</CardTitle>
            </CardHeader>
            <CardContent>
                <Accordion type="single" collapsible defaultValue="details">
                    <AccordionItem value="details">
                        <AccordionTrigger>
                            {t("settings.own_data")}
                        </AccordionTrigger>
                        <AccordionContent>
                            <OwnerProfile />
                        </AccordionContent>
                    </AccordionItem>
                    <AccordionItem value="invoicing">
                        <AccordionTrigger>
                            {t("invoicing_settings.title")}
                        </AccordionTrigger>
                        <AccordionContent>
                            <InvoicingSettings />
                        </AccordionContent>
                    </AccordionItem>
                </Accordion>
            </CardContent>
        </Card>
    );
}
