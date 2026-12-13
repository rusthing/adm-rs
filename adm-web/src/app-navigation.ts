import { configureNavComponents } from "@/components/layout/nav";
import { isRegisteredComponent } from "@/pages/registry";

/**
 * 端专属装配点：kit 同步时保护此文件。
 * 应用入口只需 import 一次，侧栏与命令面板就会按本端 registry 判断可导航页面。
 */
configureNavComponents(isRegisteredComponent);
