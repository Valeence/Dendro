import { mountModule } from '@dendro/components/ModulePage';
import { App } from './App';
import './styles/components.css';

mountModule({ id: 'components', title: { fr: 'Composants', en: 'Components' }, Page: App });
